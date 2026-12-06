//! Live capture on Linux: AF_PACKET socket with a TPACKET_V3 mmap ring
//! (SPEC 5.3), directly through libc, no libpcap. Snaplen is enforced by a
//! classic BPF program (`bitfrost_core::snap`): the base snaplen for bulk
//! data, a longer one for handshakes and name-carrying packets. One thread polls
//! all requested interfaces and runs one classifier (flow table per thread).
//!
//! Needs CAP_NET_RAW (and CAP_NET_ADMIN for promiscuous mode). Without it
//! the socket call fails with EPERM and `NoPermission` is returned so the
//! CLI can print the exact `setcap` command.

use std::fmt;
use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use anyhow::{Context, Result, bail};
use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{LinkDir, linktype};
use bitfrost_core::snap::{self, SockFilter};
use bitfrost_core::{SourceInfo, SourceKind};

use crate::feed::{self, Feed, FeedSink};
use crate::sysinfo::{self, NetIface};

// Kernel ABI constants (linux/if_packet.h, linux/if_ether.h, asm/socket.h).
const SOL_PACKET: libc::c_int = 263;
const PACKET_ADD_MEMBERSHIP: libc::c_int = 1;
const PACKET_RX_RING: libc::c_int = 5;
const PACKET_STATISTICS: libc::c_int = 6;
const PACKET_VERSION: libc::c_int = 10;
const PACKET_MR_PROMISC: libc::c_ushort = 1;
const TPACKET_V3: libc::c_int = 2;
const ETH_P_ALL: u16 = 0x0003;
const SO_ATTACH_FILTER: libc::c_int = 26;
const TP_STATUS_KERNEL: u32 = 0;
const TP_STATUS_USER: u32 = 1;
const PACKET_OUTGOING: u8 = 4;

pub const DEFAULT_SNAPLEN: u32 = 512;
const BLOCK_SIZE: u32 = 1 << 20;
const BLOCK_NR: u32 = 32;
const FRAME_SIZE: u32 = 2048;
/// A block is handed to user space at the latest after this many ms.
const RETIRE_TOV_MS: u32 = 20;

#[repr(C)]
struct TpacketReq3 {
    tp_block_size: u32,
    tp_block_nr: u32,
    tp_frame_size: u32,
    tp_frame_nr: u32,
    tp_retire_blk_tov: u32,
    tp_sizeof_priv: u32,
    tp_feature_req_word: u32,
}

#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

#[repr(C)]
struct PacketMreq {
    mr_ifindex: libc::c_int,
    mr_type: libc::c_ushort,
    mr_alen: libc::c_ushort,
    mr_address: [u8; 8],
}

#[repr(C)]
#[derive(Default)]
struct TpacketStatsV3 {
    tp_packets: u32,
    tp_drops: u32,
    tp_freeze_q_cnt: u32,
}

// Offsets inside tpacket_block_desc / tpacket3_hdr / sockaddr_ll.
const BD_STATUS: usize = 8;
const BD_NUM_PKTS: usize = 12;
const BD_FIRST: usize = 16;
const PH_NEXT: usize = 0;
const PH_SEC: usize = 4;
const PH_NSEC: usize = 8;
const PH_SNAPLEN: usize = 12;
const PH_LEN: usize = 16;
const PH_MAC: usize = 24;
const PH_SLL: usize = 48;
const SLL_PKTTYPE: usize = 10;

/// Missing CAP_NET_RAW: the CLI turns this into a `setcap` hint.
#[derive(Debug)]
pub struct NoPermission {
    pub iface: String,
    pub what: &'static str,
}

impl fmt::Display for NoPermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: missing permission ({})", self.iface, self.what)
    }
}

impl std::error::Error for NoPermission {}

#[derive(Clone, Debug)]
pub struct CaptureOptions {
    pub ifaces: Vec<String>,
    pub snaplen: u32,
    pub promisc: bool,
    /// Watcher settings (`[watch]`).
    pub watch: bitfrost_core::watch::WatchConfig,
    /// Where the known devices are kept per interface (None = keep no
    /// state).
    pub state_dir: Option<std::path::PathBuf>,
}

struct Ring {
    fd: libc::c_int,
    map: *mut u8,
    map_len: usize,
    cur: u32,
    linktype: u32,
    loopback: bool,
    source_id: u8,
    name: String,
}

// The ring is only ever used from the capture thread.
unsafe impl Send for Ring {}

impl Drop for Ring {
    fn drop(&mut self) {
        // SAFETY: map/fd were created by us and are released exactly once.
        unsafe {
            if !self.map.is_null() {
                libc::munmap(self.map as *mut libc::c_void, self.map_len);
            }
            libc::close(self.fd);
        }
    }
}

fn setsockopt<T>(
    fd: libc::c_int,
    level: libc::c_int,
    name: libc::c_int,
    val: &T,
) -> io::Result<()> {
    // SAFETY: `val` points to a properly sized, initialised value.
    let r = unsafe {
        libc::setsockopt(
            fd,
            level,
            name,
            val as *const T as *const libc::c_void,
            std::mem::size_of::<T>() as libc::socklen_t,
        )
    };
    if r != 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn is_perm(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(libc::EPERM) | Some(libc::EACCES))
}

/// (linktype, socket type) for an ARPHRD_* hardware type.
fn link_for(hw: u16) -> Result<(u32, libc::c_int)> {
    Ok(match hw {
        1 | 772 => (linktype::ETHERNET, libc::SOCK_RAW),
        801..=803 => {
            bail!(
                "interfaces in monitor mode (802.11/radiotap) are not supported yet (milestone M6)"
            )
        }
        // Tunnels, PPP and anything else: let the kernel strip the link
        // header and hand us the L3 packet.
        _ => (linktype::RAW, libc::SOCK_DGRAM),
    })
}

impl Ring {
    fn open(ifc: &NetIface, source_id: u8, snaplen: u32, promisc: bool) -> Result<Ring> {
        let (lt, sock_type) = link_for(ifc.hw_type)?;
        let proto = ETH_P_ALL.to_be() as libc::c_int;
        // SAFETY: plain syscall.
        let fd = unsafe { libc::socket(libc::AF_PACKET, sock_type | libc::SOCK_CLOEXEC, proto) };
        if fd < 0 {
            let e = io::Error::last_os_error();
            if is_perm(&e) {
                return Err(NoPermission {
                    iface: ifc.name.clone(),
                    what: "CAP_NET_RAW",
                }
                .into());
            }
            return Err(e).context("socket(AF_PACKET)");
        }
        let mut ring = Ring {
            fd,
            map: std::ptr::null_mut(),
            map_len: 0,
            cur: 0,
            linktype: lt,
            loopback: ifc.hw_type == 772,
            source_id,
            name: ifc.name.clone(),
        };
        setsockopt(fd, SOL_PACKET, PACKET_VERSION, &TPACKET_V3)
            .context("PACKET_VERSION=TPACKET_V3")?;
        // Conditional snaplen through classic BPF (see bitfrost_core::snap).
        let prog = snap::bpf_program(lt, snaplen);
        let fprog = SockFprog {
            len: prog.len() as u16,
            filter: prog.as_ptr(),
        };
        setsockopt(fd, libc::SOL_SOCKET, SO_ATTACH_FILTER, &fprog).context("SO_ATTACH_FILTER")?;
        let req = TpacketReq3 {
            tp_block_size: BLOCK_SIZE,
            tp_block_nr: BLOCK_NR,
            tp_frame_size: FRAME_SIZE,
            tp_frame_nr: BLOCK_SIZE / FRAME_SIZE * BLOCK_NR,
            tp_retire_blk_tov: RETIRE_TOV_MS,
            tp_sizeof_priv: 0,
            tp_feature_req_word: 0,
        };
        setsockopt(fd, SOL_PACKET, PACKET_RX_RING, &req).context("PACKET_RX_RING")?;
        let len = (BLOCK_SIZE * BLOCK_NR) as usize;
        // SAFETY: mapping the ring the kernel just allocated for this socket.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(io::Error::last_os_error()).context("mmap ring");
        }
        ring.map = map as *mut u8;
        ring.map_len = len;
        // SAFETY: zeroed sockaddr_ll with the fields bind() needs.
        let mut sll: libc::sockaddr_ll = unsafe { std::mem::zeroed() };
        sll.sll_family = libc::AF_PACKET as u16;
        sll.sll_protocol = ETH_P_ALL.to_be();
        sll.sll_ifindex = ifc.index as i32;
        // SAFETY: valid sockaddr_ll and its size.
        let r = unsafe {
            libc::bind(
                fd,
                &sll as *const libc::sockaddr_ll as *const libc::sockaddr,
                std::mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
            )
        };
        if r != 0 {
            return Err(io::Error::last_os_error())
                .with_context(|| format!("bind to {}", ifc.name));
        }
        if promisc {
            let mreq = PacketMreq {
                mr_ifindex: ifc.index as i32,
                mr_type: PACKET_MR_PROMISC,
                mr_alen: 0,
                mr_address: [0; 8],
            };
            if let Err(e) = setsockopt(fd, SOL_PACKET, PACKET_ADD_MEMBERSHIP, &mreq) {
                if is_perm(&e) {
                    return Err(NoPermission {
                        iface: ifc.name.clone(),
                        what: "CAP_NET_ADMIN for promiscuous mode",
                    }
                    .into());
                }
                return Err(e).context("promiscuous mode");
            }
        }
        // Drain stats so the first reading only counts our own drops.
        let _ = ring.kernel_stats();
        Ok(ring)
    }

    #[inline]
    fn block(&self, i: u32) -> *mut u8 {
        // SAFETY: i < BLOCK_NR, so the offset stays within the mapping.
        unsafe { self.map.add((i * BLOCK_SIZE) as usize) }
    }

    #[inline]
    fn status(&self, blk: *mut u8) -> &AtomicU32 {
        // SAFETY: block_status is a naturally aligned u32 shared with the
        // kernel; accessing it atomically gives the required ordering.
        unsafe { &*(blk.add(BD_STATUS) as *const AtomicU32) }
    }

    /// Process every block that is ready. Returns packets handled.
    fn drain(&mut self, f: &mut impl FnMut(&Ring, u64, &[u8], u32, LinkDir)) -> usize {
        let mut n = 0;
        for _ in 0..BLOCK_NR {
            let blk = self.block(self.cur);
            if self.status(blk).load(Ordering::Acquire) & TP_STATUS_USER == 0 {
                break;
            }
            // SAFETY: the kernel owns the layout of a released block; every
            // offset is checked against BLOCK_SIZE before reading.
            unsafe {
                let rd32 = |p: *const u8, o: usize| (p.add(o) as *const u32).read_unaligned();
                let num = rd32(blk, BD_NUM_PKTS);
                let mut off = rd32(blk, BD_FIRST) as usize;
                for _ in 0..num {
                    if off + PH_SLL + 12 > BLOCK_SIZE as usize {
                        break;
                    }
                    let ph = blk.add(off);
                    let snap = rd32(ph, PH_SNAPLEN) as usize;
                    let wire = rd32(ph, PH_LEN);
                    let mac = (ph.add(PH_MAC) as *const u16).read_unaligned() as usize;
                    let ts = rd32(ph, PH_SEC) as u64 * 1_000_000_000 + rd32(ph, PH_NSEC) as u64;
                    let pkttype = *ph.add(PH_SLL + SLL_PKTTYPE);
                    if off + mac + snap <= BLOCK_SIZE as usize
                        && !(self.loopback && pkttype == PACKET_OUTGOING)
                    {
                        let data = std::slice::from_raw_parts(ph.add(mac), snap);
                        f(self, ts, data, wire, LinkDir::from_pkttype(pkttype));
                        n += 1;
                    }
                    let next = rd32(ph, PH_NEXT) as usize;
                    if next == 0 {
                        break;
                    }
                    off += next;
                }
            }
            self.status(blk).store(TP_STATUS_KERNEL, Ordering::Release);
            self.cur = (self.cur + 1) % BLOCK_NR;
        }
        n
    }

    /// (packets, drops) since the last call (reading resets the kernel counters).
    fn kernel_stats(&self) -> io::Result<(u32, u32)> {
        let mut st = TpacketStatsV3::default();
        let mut len = std::mem::size_of::<TpacketStatsV3>() as libc::socklen_t;
        // SAFETY: buffer and length match.
        let r = unsafe {
            libc::getsockopt(
                self.fd,
                SOL_PACKET,
                PACKET_STATISTICS,
                &mut st as *mut TpacketStatsV3 as *mut libc::c_void,
                &mut len,
            )
        };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((st.tp_packets, st.tp_drops))
    }
}

/// Open all rings (fails fast on the first error) and start the thread.
pub fn spawn_capture(opts: &CaptureOptions) -> Result<Feed> {
    if opts.ifaces.is_empty() {
        bail!("no interface given (--iface)");
    }
    let all = sysinfo::interfaces();
    let mut rings = Vec::new();
    let mut sources = Vec::new();
    let mut local: Vec<IpAddr> = Vec::new();
    for (i, name) in opts.ifaces.iter().enumerate() {
        let Some(ifc) = all.iter().find(|x| &x.name == name) else {
            let names: Vec<_> = all.iter().map(|x| x.name.as_str()).collect();
            bail!(
                "interface '{name}' does not exist (available: {})",
                names.join(", ")
            );
        };
        if !ifc.up {
            log::warn!("interface {name} is down (DOWN), nothing will be seen yet");
        }
        rings.push(Ring::open(ifc, i as u8, opts.snaplen, opts.promisc)?);
        sources.push(SourceInfo {
            id: i as u8,
            name: name.clone(),
            kind: if ifc.wireless {
                SourceKind::Wifi
            } else {
                SourceKind::Net
            },
        });
        local.extend(ifc.addrs.iter().copied());
    }
    let name = format!("live {}", opts.ifaces.join("+"));
    // This host comes from the system: every address of the captured
    // interfaces and the gateways of their default routes.
    let identity: Vec<_> = opts.ifaces.iter().map(|i| sysinfo::identity(i)).collect();
    for id in &identity {
        log::info!(
            "this host on {}: {:?}, gateway {:?}",
            id.iface,
            id.addrs,
            id.gateways
        );
    }
    let (sink, mut feed) = feed::channel(
        feed::DEFAULT_EVENT_RING,
        feed::DEFAULT_STRING_RING,
        name,
        sources,
    );
    let net = bitfrost_core::netmodel::shared();
    feed.net = Some(net.clone());
    // On-link networks and default-route gateways (rc8).
    let link: (Vec<_>, Vec<IpAddr>) = (
        identity
            .iter()
            .flat_map(|i| i.nets.iter().copied())
            .collect(),
        identity
            .iter()
            .flat_map(|i| i.gateways.iter().copied())
            .collect(),
    );
    log::info!(
        "on-link networks: {:?}",
        link.0.iter().map(|c| c.to_string()).collect::<Vec<_>>()
    );
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let handle = std::thread::Builder::new()
        .name("bitfrost-capture".into())
        .spawn({
            let watch = opts.watch.clone();
            let store = opts
                .state_dir
                .clone()
                .map(|d| crate::known::Store::open(d, &opts.ifaces));
            move || capture_thread(rings, local, link, watch, store, sink, net, &stop2)
        })
        .context("cannot spawn capture thread")?;
    feed.identity = identity;
    Ok(feed.with_worker(stop, handle))
}

/// The known-devices files are written this often (and when capture stops).
const SAVE_EVERY_S: u64 = 60;

#[allow(clippy::too_many_arguments)]
fn capture_thread(
    mut rings: Vec<Ring>,
    local: Vec<IpAddr>,
    link: (Vec<bitfrost_core::netmodel::Cidr>, Vec<IpAddr>),
    mut watch: bitfrost_core::watch::WatchConfig,
    mut store: Option<crate::known::Store>,
    mut sink: FeedSink,
    net: bitfrost_core::netmodel::Shared,
    stop: &AtomicBool,
) {
    if let Some(s) = &store {
        watch.remembered = s.macs();
        watch.ret.quiet_macs = s.quiet();
        log::info!("{} devices known from earlier runs", watch.remembered.len());
    }
    let mut c = Classifier::new(Config {
        watch,
        ..Config::default()
    });
    let mut last_save = std::time::Instant::now();
    // A name given in the viewer (N in the info card) is saved at once.
    let mut names_gen = bitfrost_core::devnames::user_generation();
    c.set_vantage(bitfrost_core::netmodel::Vantage::Interface, &local);
    c.set_local_addrs(local);
    c.set_iface_nets(link.0, link.1);
    c.set_net_shared(net);
    let mut mode = c.net.active();
    log::info!("capture mode: {}", c.net.snapshot().describe());
    let mut pfds: Vec<libc::pollfd> = rings
        .iter()
        .map(|r| libc::pollfd {
            fd: r.fd,
            events: libc::POLLIN | libc::POLLERR,
            revents: 0,
        })
        .collect();
    let mut last_stats = std::time::Instant::now();
    let mut total_drops = 0u64;
    while !stop.load(Ordering::Relaxed) {
        let mut handled = 0;
        for r in rings.iter_mut() {
            handled += r.drain(&mut |ring, ts, data, wire, dir| {
                if let Some(ev) = c.process_with(
                    &RawPacket {
                        ts_ns: ts,
                        linktype: ring.linktype,
                        data,
                        wire_len: wire,
                        dir,
                        source_id: ring.source_id,
                    },
                    &mut sink,
                ) {
                    sink.push(ev);
                }
            });
        }
        if c.net.active() != mode {
            mode = c.net.active();
            log::info!("capture mode: {}", c.net.snapshot().describe());
        }
        let gen_now = bitfrost_core::devnames::user_generation();
        if let Some(s) = &mut store
            && (last_save.elapsed().as_secs() >= SAVE_EVERY_S || gen_now != names_gen)
        {
            last_save = std::time::Instant::now();
            names_gen = gen_now;
            s.update(&c.watch.seen_devices());
            s.set_labels(&bitfrost_core::devnames::user_names());
            s.save();
        }
        if last_stats.elapsed().as_secs() >= 1 {
            last_stats = std::time::Instant::now();
            for r in &rings {
                if let Ok((_, drops)) = r.kernel_stats()
                    && drops > 0
                {
                    total_drops += drops as u64;
                    sink.counters()
                        .capture_dropped
                        .fetch_add(drops as u64, Ordering::Relaxed);
                    log::warn!(
                        "{}: kernel dropped {drops} packets (total {total_drops})",
                        r.name
                    );
                }
            }
        }
        if handled == 0 {
            // SAFETY: pfds is a valid array of pollfd.
            unsafe {
                libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 100);
            }
        }
    }
    if let Some(s) = &mut store {
        s.update(&c.watch.seen_devices());
        s.set_labels(&bitfrost_core::devnames::user_names());
        s.save();
    }
    log::info!(
        "capture finished: {} packets, {} flows, dropped by kernel {total_drops}",
        c.stats.packets,
        c.flows().stats.created
    );
}

/// Path of the running binary for the setcap hint.
pub fn setcap_command() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "/path/to/bitfrost".into());
    format!("sudo setcap cap_net_raw,cap_net_admin+ep {exe}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_sizes() {
        assert_eq!(std::mem::size_of::<TpacketReq3>(), 28);
        assert_eq!(std::mem::size_of::<SockFilter>(), 8);
        assert_eq!(std::mem::size_of::<PacketMreq>(), 16);
        assert_eq!(std::mem::size_of::<TpacketStatsV3>(), 12);
        assert_eq!(std::mem::size_of::<libc::sockaddr_ll>(), 20);
        assert_eq!(BLOCK_SIZE % FRAME_SIZE, 0);
    }

    #[test]
    fn link_mapping() {
        assert_eq!(link_for(1).unwrap(), (linktype::ETHERNET, libc::SOCK_RAW));
        assert_eq!(link_for(65534).unwrap(), (linktype::RAW, libc::SOCK_DGRAM));
        assert!(link_for(803).is_err());
    }

    /// Without CAP_NET_RAW the error must be `NoPermission` (this is what
    /// the CLI turns into the setcap hint). Skipped when we do have it.
    #[test]
    fn no_permission_is_reported() {
        if sysinfo::has_cap(sysinfo::CAP_NET_RAW) {
            return;
        }
        let err = spawn_capture(&CaptureOptions {
            ifaces: vec!["lo".into()],
            snaplen: DEFAULT_SNAPLEN,
            promisc: false,
            watch: Default::default(),
            state_dir: None,
        })
        .err()
        .expect("must fail without CAP_NET_RAW");
        assert!(err.downcast_ref::<NoPermission>().is_some(), "{err:#}");
    }

    /// Live capture on loopback. Needs CAP_NET_RAW; run it inside an
    /// unprivileged user+network namespace (no real root, no sudo):
    /// `unshare -rn sh -c 'ip link set lo up; <test-binary> --ignored live_loopback'`
    #[test]
    #[ignore]
    fn live_loopback() {
        use std::net::UdpSocket;
        use std::time::{Duration, Instant};
        let mut feed = spawn_capture(&CaptureOptions {
            ifaces: vec!["lo".into()],
            snaplen: 128,
            promisc: false,
            watch: Default::default(),
            state_dir: None,
        })
        .expect("capture on lo");
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let payload = vec![0x41u8; 1000];
        let t0 = Instant::now();
        let mut seen = 0usize;
        let mut max_len = 0usize;
        while t0.elapsed() < Duration::from_secs(3) && seen < 50 {
            tx.send_to(&payload, rx.local_addr().unwrap()).unwrap();
            std::thread::sleep(Duration::from_millis(5));
            feed.drain_events(usize::MAX, |e| {
                if e.kind == bitfrost_core::kind::UDP
                    && e.dst_port == rx.local_addr().unwrap().port()
                {
                    seen += 1;
                    max_len = max_len.max(e.len as usize);
                    assert_eq!(e.sample, [0x41; 8]);
                    assert_eq!(e.class, bitfrost_core::class::PLAIN_TEXT);
                }
            });
        }
        assert!(seen >= 20, "captured only {seen} packets");
        // Wire length is the original, not the 128 B snaplen.
        assert_eq!(max_len, 1000 + 8 + 20 + 14);
        println!("live_loopback: {seen} packets captured");

        // M2: the conditional snaplen program is accepted by the kernel and
        // keeps handshakes whole although the base snaplen is 128 B: the
        // SNI of a post-quantum ClientHello (TCP) and of a ClientHello split
        // over two QUIC Initials (UDP) must be found.
        use bitfrost_core::pktgen::{self, HelloSpec};
        use std::io::Write;
        let mut rng = bitfrost_core::Rng::new(5);
        let lst = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut cli = std::net::TcpStream::connect(lst.local_addr().unwrap()).unwrap();
        let (_srv, _) = lst.accept().unwrap();
        let hello = pktgen::tls_record(&pktgen::client_hello_msg(
            &HelloSpec::chrome_like("live-tls.example", true),
            &mut rng,
        ));
        assert!(hello.len() > 1500);
        cli.write_all(&hello).unwrap();
        let dgrams = pktgen::quic_client_initials(
            bitfrost_core::app::quic::V1,
            &[9, 8, 7, 6, 5, 4, 3, 2],
            &HelloSpec::chrome_quic("live-quic.example"),
            2,
            &mut rng,
        );
        let qtx = UdpSocket::bind("127.0.0.1:0").unwrap();
        for d in &dgrams {
            qtx.send_to(d, rx.local_addr().unwrap()).unwrap();
        }
        let mut strings = Vec::new();
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
            feed.drain_events(usize::MAX, |_| {});
            while let Some(s) = feed.pop_string() {
                strings.push(s.text);
            }
            let tls = strings
                .iter()
                .any(|s| s.starts_with("live-tls.example · h2 · TLS1.3 · PQ"));
            let quic = strings
                .iter()
                .any(|s| s.starts_with("live-quic.example · h3") && s.ends_with("QUIC"));
            if tls && quic {
                println!("live_loopback: SNI found over TCP and QUIC with base snaplen 128");
                return;
            }
        }
        panic!("SNI not found, strings: {strings:?}");
    }
}
