# Bitfrost – live visualization of data flow in Matrix style

Name: **Bitfrost** (bit + frost; a nod to Bifröst, the rainbow bridge between worlds, along which data flows).
Binary: `bitfrost`. Language: Rust. GPU: wgpu. Target: Linux, later Windows.

It is an "amusement park for IT people": an office screen you can stare at. It must
be fast, beautiful and truthful – every pixel corresponds to a real packet or I/O
operation, it just is not shown 1:1 when there is too much data.

---

## 0. Rules for the agent

- Proceed milestone by milestone (chapter 11). After each milestone: build without warnings,
  `cargo clippy -- -D warnings`, tests, commit, short summary.
- Do not put a Co-Authored-By line or any other attribution into commits.
- Every milestone must be runnable in `--demo` mode (synthetic data, no root),
  so the result can be clicked through. At the end of a milestone, write the exact
  command to run it and the path to the release binary.
- If the machine you are working on has no display, use `bitfrost snapshot`
  (offscreen render to PNG, see 9.4) for your own checks.
- The project is licensed **GPL-3.0-only**. Dependencies must be GPL-3.0
  compatible (checked by `cargo deny`, `deny.toml`); fonts under the OFL or
  similar; verify the license and record it in `THIRD_PARTY_LICENSES`
  (`cargo about`).
- Fingerprints: JA4 (TLS client) is BSD-3-Clause and fine. The other JA4+
  fingerprints (JA4S, JA4H, JA4X, JA4SSH, JA4T, JA4L, ...) are under the FoxIO
  License 1.1, which is not GPL compatible: **do not implement them**.
- Clean room: no code, rules or signatures copied from projects with an
  incompatible license (CONTRIBUTING.md).

---

## 1. What it does (summary)

- Captures traffic on network interfaces (LAN, WiFi, VPN, loopback),
  optionally the WiFi "air" in monitor mode, and I/O on disks (NVMe, SATA, USB).
- Classifies every packet/I/O at runtime: protocol, encrypted / unencrypted /
  compressed, direction, size, flow.
- Where possible, extracts readable text (DNS names, TLS SNI, device names,
  banners) and images from unencrypted transfers.
- Renders everything on the GPU in several scenes (rain, skyline with peaks, tunnel,
  byte map, disk orbit, WiFi sky).
- The screen can be split into multiple panes (each pane = source + scene).
- Fullscreen, multi-monitor.
- Optional sonification: traffic plays tones, trills, drums and a background pad.
- The probe (capture) and the viewer can be run separately: probe on a server,
  viewer on the PC at the monitor (also on Windows).

---

## 2. What can be distinguished at runtime

### 2.1 Network – regular interface (ethernet, WiFi in normal mode, VPN)

From the OS point of view, WiFi in normal mode looks like ethernet: frames are already
decrypted from WPA2/3 and carry an 802.3 header. So we see the machine's own traffic
plus the segment's broadcast/multicast (and the whole segment if the port is mirrored).

| Layer | What we detect | How | Note |
|---|---|---|---|
| L2 | EtherType, VLAN, broadcast/multicast/unicast, ARP, LLDP, STP, LACP | header | ARP and broadcast = wave across the whole pane |
| L3 | IPv4/IPv6, ICMP/ICMPv6 (ping, unreachable, ND/RA), TTL, fragments | header | TTL -> estimate of the peer's OS (64/128/255) |
| L4 | TCP/UDP/SCTP, ports, TCP flags (SYN, SYN-ACK, FIN, RST, PSH), retransmissions, window | header + flow state | connection phase = different shape/sound |
| Flow | 5-tuple, direction (in/out/local), lifetime, volume, pps, RTT from handshake | flow table | flow = rain column / skyline tower |
| L7 | see table 2.2 | signatures + ports + first packets of the flow | detection only on the first ~4 packets of each direction, result cached on the flow |

### 2.2 Application layer protocols (recognizable without decryption)

| Protocol | Recognition | What is readable in plaintext |
|---|---|---|
| DNS (UDP/TCP 53) | parser | queried names, record type, answers (IP) |
| DoT (853), DoH (443) | port / SNI of known resolvers | nothing, only the fact that it is encrypted DNS |
| mDNS (5353), LLMNR, NetBIOS-NS, SSDP (1900), WS-Discovery | parser | device and service names (printers, TVs, phones) |
| DHCP / DHCPv6 | parser | client hostname, vendor class, offered IP |
| TLS 1.2/1.3 | ClientHello signature (0x16 0x03 0x0x) | SNI (unless ECH), ALPN (h2, http/1.1), version, JA4 fingerprint; the rest is encrypted |
| TLS with ECH | encrypted_client_hello extension | only public_name (front), the real host is hidden |
| QUIC / HTTP/3 (UDP 443) | long header, version | Initial packets can be decrypted (keys are derived from the Destination Connection ID per RFC 9001), so SNI and ALPN are readable; encrypted afterwards |
| HTTP/1.x (plaintext) | method at the start of the payload | full headers, URL, Content-Type, body (images, text) |
| SSH | banner "SSH-2.0-" | client/server version, then encrypted |
| SMTP/IMAP/POP3/FTP without TLS, STARTTLS | banner / commands | banners, commands up to STARTTLS |
| WireGuard (UDP) | first byte type 1-4 + fixed handshake lengths | nothing, but we can tell handshake vs data vs keepalive |
| OpenVPN, IPsec ESP/IKE, GRE, VXLAN | signatures / IP protocol | nothing / inner headers for unencrypted tunnels |
| NTP, SNMP v1/v2c, Syslog UDP | parser | SNMP community and OID, syslog messages |
| SMB2/3, RDP, VNC | signatures | share names for unencrypted SMB, otherwise only the type |
| RTP/RTCP, SIP, STUN/TURN (WebRTC) | heuristics + parser | SIP headers; RTP payload unencrypted only for old VoIP |
| BitTorrent, Steam, game protocols | signatures | type |
| MQTT, Modbus/TCP, BACnet (IoT, buildings) | parser | topic / registers |

Classification is done by our own lightweight classifier (ports + signatures +
stateful heuristics). nDPI may be attached later via FFI as an optional
backend, not in the first milestones.

### 2.3 Encrypted vs unencrypted vs compressed

On each payload (a sample of the first up to 256 B, for a flow continuously as a sliding window):

1. **A known protocol** takes precedence (TLS application data = encrypted,
   even if the sample entropy says otherwise).
2. **Shannon entropy** per byte (log2 table precomputed, no float log
   in the hot path): < 5 b/B = text/structure, 5-7.2 = binary structure,
   > 7.2 = encrypted or compressed.
3. **Chi-squared uniformity test** (256 bins) distinguishes encrypted data
   (almost perfectly uniform) from compressed data (deflate, JPEG, video have
   deviations). On short samples this is uncertain -> the result is a
   probability, not a binary value.
4. **Share of printable ASCII** and UTF-8 validity -> "readable text".
5. **Magic bytes**: JPEG FF D8 FF, PNG 89 50 4E 47, GIF 47 49 46 38,
   gzip 1F 8B, zip 50 4B 03 04, zstd 28 B5 2F FD, PDF %PDF, MP4 ftyp...

Output class (u8): `PLAIN_TEXT`, `PLAIN_BINARY`, `COMPRESSED`, `MEDIA`,
`ENCRYPTED`, `UNKNOWN_HIGH_ENTROPY`, plus confidence 0-255.

### 2.4 What can be assembled into an image or text (reality)

Most traffic today is TLS/QUIC, so "images from packets" will be rare.
Hence three levels:

- **Always: bytes as pixels.** The payload of each flow is poured into a tile
  laid out along a Hilbert curve (inspired by binvis.io / cantor.dust).
  Encrypted flow = uniform colored noise, text = fine structure, binaries =
  blocks. This works on everything and is the most beautiful "image from data".
- **Text that actually exists:** DNS names, SNI, ALPN, mDNS/SSDP/NetBIOS
  device names, DHCP hostname, HTTP headers and URLs (plaintext), SSH/SMTP/FTP
  banners, SNMP community, syslog messages. These strings go into the
  "ticker" and into the falling rain columns as real characters.
- **Images from unencrypted HTTP:** TCP flow reassembly, extraction of
  JPEG/PNG/GIF by Content-Type and magic bytes (like driftnet). Realistically:
  internal websites, printers, IP cameras with MJPEG over HTTP, old devices.
  MJPEG camera = live image assembled from frames. Images are displayed as a
  mosaic (see privacy, ch. 8).
- **Out of scope:** TLS decryption (no MITM), playback of other people's calls
  from RTP.

### 2.5 WiFi "air" (monitor mode, optional)

On a second adapter in monitor mode (radiotap headers) the whole surroundings are visible:

- network beacons (SSID, channel, signal strength RSSI, security WPA2/WPA3/open),
- probe requests (devices looking for known networks; MACs are often randomized),
- data frames (encrypted CCMP/GCMP, we only see size, direction, RSSI, MCS),
- management: auth/assoc/deauth (deauth flood = anomaly),
- channel switching (channel hopping optional).

Visually: each device is a star, distance from the center = RSSI, color =
type (AP, client, unknown), pulses = beacons, flash = data.

### 2.6 Disks

| Source | What we see | Permissions |
|---|---|---|
| eBPF tracepoints `block:block_rq_issue` / `block_rq_complete` (or `block_io_start`) | device, sector (LBA), size, R/W/flush/discard, latency, process (comm, pid) | CAP_BPF + CAP_PERFMON |
| eBPF fentry/kprobe on VFS read/write | process, file (dentry name), size, and **a sample of the first 64 B of the buffer** -> entropy, so even on disk we distinguish text / compressed / encrypted | CAP_BPF + CAP_PERFMON |
| `/proc/diskstats` (fallback, no privileges) | only aggregate IOPS and throughput per device | none |
| sysfs | device type (NVMe, SATA SSD/HDD rotational, USB, dm-crypt, md RAID) | none |

Note: under LUKS the block layer always sees ciphertext, the VFS layer sees
plaintext. That is a nice visual contrast (the same operation transparent on top,
"obsidian" below).

eBPF via the `aya` crate (pure Rust, no BCC). Compile the programs at build time,
separately for CO-RE (BTF). If eBPF fails, automatically fall back to diskstats and
show "disk: aggregates only" in the HUD.

### 2.7 Anomalies (highlighting, not an IDS)

The Watcher (`bitfrost_core::watch`) is passive: it never sends a packet and
never blocks. Every detector has a documented rule, thresholds in `[watch]`,
fixed memory (no allocation per packet) and positive and negative tests.
During the first `learn_seconds` (default 120) it learns the network: devices,
gateway, DHCP server, IPv6 routers and DNS resolvers (anything configured is
trusted from the start).
Live capture keeps the devices it sees per interface in
`~/.local/state/bitfrost/devices-<iface>.tsv` (MAC, first / last seen,
vendor, announced names) and loads them on start (`remember_devices`,
default on); demo and replay keep no state. Scenes highlight an anomaly's
culprit from its evidence (the sender of its marked packets), never the other
end of the flow.

| Detector | Rule | Severity | Not reported |
|---|---|---|---|
| port-scan | one source, bare SYN to `scan_ports` (16) distinct ports of a target within `scan_window_seconds` (5) | warning | completed connections |
| new-device | a MAC not seen while learning, not seen in an earlier live run (known-devices state) and not in `known_macs` sends a second frame | warning | devices seen while learning or in earlier runs |
| arp-spoof | an IP's MAC changes while the old owner is still active (within `arp_quiet_seconds`, 300); gateway = alert, other = warning | alert / warning | gratuitous ARP at boot, DHCP renumbering after a quiet period, VRRP / HSRP / CARP virtual MACs, solicited answers of a moved address |
| rogue-dhcp | OFFER / ACK from a server other than the configured or learned one, or a different router / DNS option from the known server | alert | the known server's renewals |
| rogue-ra | RA from an unknown router, the known router's address from another MAC, lifetime 0 that still carries a prefix or RDNSS (alert); prefix or RDNSS changes of the known router (warning) | alert / warning | the known router's periodic RAs |
| llmnr-poison | LLMNR / NBNS answers for names the responder does not own, for names another host announced, or for more than `llmnr_names` (3) names a minute; mDNS answers for names another host announced | alert (mDNS: warning) | normal mDNS announcements, a device answering its own name after renumbering, the Bonjour sleep proxy |
| mac-flood | new source MACs per second above `max(mac_flood_rate, flood_factor × baseline)` | alert | normal arrivals |
| syn-flood | half-open SYNs per second to one target above `max(syn_flood_rate, flood_factor × baseline)` | alert | the probes of a port scan |
| rst-storm | RSTs per second to one target above `max(rst_storm_rate, flood_factor × baseline)` | warning | |
| foreign-dns | DNS queries to a resolver neither configured nor learned (the known DHCP server's DNS option, the known router's RDNSS, every resolver used while learning, or the first one seen when none is known); one incident per device | info | |
| dns-tunnel | one client's plain DNS questions under one registered domain in a sliding 120 s window show at least three of four signals: ≥ `dns_tunnel_names` (40) different names; ≥ 50 % of the names with an encoded-looking label (≥ 24 characters, entropy ≥ 3.2 bits, ≥ 2 digits); ≥ 30 % TXT / NULL / CNAME questions; ≥ `dns_tunnel_bytes` (16384) carried in names and answers. One signal, or two, never trigger. One incident per client and domain | warning | reverse DNS, DNS-SD (`_tcp`, `_udp`), mDNS; domains in `dns_tunnel_ignore`; CDN and cloud names, DNSBL, mail policy records, tracking subdomains (too few signals); a resolver that forwards the client's questions |
| cleartext-login | a password sent without encryption: HTTP `Authorization: Basic` (any TCP port), FTP `PASS`, POP3 `PASS` / `AUTH PLAIN` / `AUTH LOGIN`, IMAP `LOGIN` / `AUTHENTICATE PLAIN` / `LOGIN`, SMTP `AUTH PLAIN` / `LOGIN` (ports 21, 110, 143, 25, 587), an answer to a Telnet password prompt (23). One incident per client, server and protocol, then a counter | warning | anything after STARTTLS / AUTH TLS (TLS records from the client), challenge-response logins, anonymous FTP, a host talking to itself |
| return | a known device (learned, remembered or in `known_macs`) sends again after no packet from its MAC for longer than `[watch.return] absent_after` (2 h); optionally only the MACs or names in `watch`; on by default (`enabled`) | notice | absences shorter than `absent_after`; devices never seen before (new-device) |

**Privacy of logins (binding).** The password is never stored, logged, shown,
hashed or measured, not even its length; the user name is not kept either. The
parser compares the bytes in place with the protocols' keywords and notes only
that a secret was present. The evidence is protocol, client, server and port.
A packet with a login or a part of one gives no payload sample, no strings
from it, a fixed entropy, and counts as 64 bytes whatever its length (so the
byte counters are slightly off for such packets). `user:password@` is cut from
URLs. A password typed over Telnet is one packet per key; the packets are
shown as packets. Tests run every login fixture with a marker user name and
password and search events, evidence, flow records, the log, text and JSON
output, everything the window draws and the known-devices file for any
5-character piece of them, plain or Base64.

**DNS tunnels** are judged in plain DNS only (UDP and TCP port 53): DoH and
DoT are encrypted and not covered. The wording is "looks like a DNS tunnel",
never "is". `dns_tunnel_ignore` replaces the built-in list of services that
send encoded data in DNS by design: `sophosxl.net`, `avqs.mcafee.com`,
`avts.mcafee.com`, `e5.sk` (ESET), `hash.cymru.com` (file hash lookups),
`dq.spamhaus.net`, `ebl.msbl.org` (hashed mail addresses). The registered
domain is estimated without the public suffix list: two labels, three under
short country suffixes such as `co.uk`.

Every detector can be switched on and off while a source runs (Settings →
Detectors; `[watch] disable`).

Evidence per anomaly: detector, severity, the matched rule in plain words,
IPs and MACs (with the OUI vendor), first and last time, packets and
occurrences, and the detector's fields. An incident is keyed by (detector,
key); repeats update it (at most every 2 s) and aggregate into one line
with a counter.

Display by severity: info = a line in the anomaly box only; notice (orange
◆, between info and warning) = plus a line in the event log and a soft
in-scale chime, no glitch, no scene marks; warning = plus
the earcon and the scenes' anomaly marks; alert = plus a red glitch of every
panel and a larger anomaly box for a few seconds. A click on an anomaly line
(or the box) opens its info card; privacy levels and promo mode apply.
`bitfrost watch` prints the same evidence to stdout (text or `--json`).

Device names (`bitfrost_core::devnames`): one name per MAC from `[devices]`
or set with N in the info card of a LAN device (saved as the 6th column of
the known-devices file by live capture; session-only in demo and replay).
Names replace or accompany the vendor in labels, cards, the anomaly box, the
event log and `bitfrost watch`; they are local-name spans, so promo fakes
them and stealth hides them.

Not yet: deauth flood on WiFi (needs monitor mode),
ransomware pattern on disks (many high-entropy writes from one process).

---

## 3. Visual language

### 3.0 Truthfulness principle

Binding for all scenes (existing and future) and for sound; the full text is
in `SCENES.md`, ch. 0.1. In short: every object is an entity from the data, every
change (motion, speed, size, brightness, color, tone, chord) is bound to a
measured quantity; without data, both image and sound stand still. No randomness in
the image or in musical decisions: whatever merely distinguishes objects (column,
angle, rotation, pitch) is derived from a hash of the identity (flow_id, IP, MAC,
name). When there is more data than can be shown, every N-th item is sampled
deterministically and the HUD shows "shown 1:N". Highlighting (flash, glitch,
earcon) is only ever a reaction to a real event. Style (bloom, scanlines, dither)
never moves on its own. Demo is labeled DEMO in the HUD. Allowed: noise as sound
material (hi-hat, cymbal) and selection when the synthesizer is overloaded.

This is enforced by the silence test (`SCENES.md` 0.1) as an automated test:
`bitfrost snapshot --demo --traffic 0 --check-still` (after 10 s of simulation
the image must not change by a single pixel during the next second), the same input
twice must produce the same image, and `bitfrost audio-render --empty` may contain
only the cricket.

**UI language, legend and help.** The UI is natively English, with language files
(Fluent `.ftl`) for en, cs, ja, de, zh-CN, es; no hardcoded UI text. Each scene
provides a legend (`Scene::legend()`) that explains every object and effect for a
non-expert; a test checks that every object/effect type has a legend entry. A
permanent, discreet corner hint "? = help   L = legend" is shown (hidden with H).

### 3.1 Class colors (default palette, configurable)

| Class | Color |
|---|---|
| Plaintext (HTTP, DNS, mDNS...) | matrix green `#39ff6a`, character head white |
| TLS / HTTPS | cold azure `#2fd6ff` |
| QUIC / HTTP/3 | light blue with a sparkle `#7fb2ff` |
| VPN (WireGuard, IPsec, OpenVPN) | purple `#b56bff` |
| SSH | amber `#ffb23f` |
| Compressed / media | turquoise `#3fffd2` |
| Unknown high entropy | grayish white `#cfd8dc` |
| Broadcast / ARP / discovery | pale green wave |
| ICMP | white rings |
| Disk read | blue `#4f8cff` |
| Disk write | orange `#ff7a2f` |
| Anomaly | red `#ff2a4d` + glitch |

### 3.2 Shapes

- TCP segment = cube (SYN = wireframe outline, data = solid, FIN = disintegrates into
  particles, RST = red flash).
- UDP = droplet/sphere. QUIC = elongated needle (speed).
- TLS record = crystal (octahedron); the longer the flow lives, the more facets.
- VPN = hexagon that "swallows" other shapes (tunnel).
- ICMP = expanding ring.
- ARP/broadcast = horizontal wave across the whole pane.
- Disk = arc on an orbit (see the Orbit scene).
- Shape size = log(packet length). Brightness = age (new ones glow). Direction:
  incoming from the top/back, outgoing from the bottom/front.

### 3.3 Scenes (each pane has one)

1. **Rain** – classic matrix rain. Column = flow (not packet). Characters = real
   payload bytes mapped to katakana/hex/ASCII: readable text is shown as
   text (DNS names, SNI), encrypted data as katakana. Fall speed =
   flow throughput. Shapes from 3.2 occasionally fly between the columns.
2. **Skyline** – 3D city/terrain: X axis = port (logarithmically grouped),
   Z axis = peer (hash of IP), height = current throughput, afterglow =
   history. The camera slowly circles. Peaks grow and fade away;
   the name (SNI/DNS) hangs on top of the tallest towers.
3. **Tunnel** – packets fly through a tunnel toward the viewer (incoming) or away
   (outgoing); the tunnel walls pulse with pps.
4. **Bytemap** – Hilbert tile of the payload (ch. 2.4) for the top N flows side by
   side, with a flow label. Encrypted = noise, text = structure.
5. **Orbit** – disk as a circle: angle = LBA (0 to capacity), reads blue, writes
   orange, arc length = I/O size, the "head" (line) jumps to the last
   sector, a heatmap accumulates frequently used regions. In the center IOPS, MB/s,
   latency p50/p99 and top processes.
6. **Air** – WiFi sky (ch. 2.5).
7. **Ticker / HUD** – overlay in all scenes: source name, pps, Mbit/s,
   class ratio bar, terminal-style "typed" stream of decoded strings, anomaly
   log. Can be hidden.

### 3.4 Post-processing

HDR render target (rgba16f), bloom (dual-kawase), trails via a feedback buffer
(fading previous frame), subtle scanlines, optionally CRT curvature and
chromatic aberration (off by default). Everything can be turned off.

### 3.5 Autopilot

Mode for an office screen: scenes rotate every N minutes, the camera
moves on its own, on an anomaly the pane is enlarged to full screen for 10 s.

---

## 4. Sound (sonification)

Inspiration: Peep (Network Auralizer) – traffic as a soundscape that
sounds "normal", and a person hears deviations on their own.

- Sound is **on** by default since v0.7.2 (`--mute` or `[audio] enabled = false` start
  muted). `M` toggles. The output is opened at start; without a device one warning is
  logged and the program continues silently.
- Everything quantized to a rhythmic grid (default 112 BPM, sixteenth notes), tones only
  from a scale (default minor pentatonic, optionally Dorian, Phrygian), so
  it never sounds like noise.
- Max polyphony 24 voices; on overload, sample (play only some of the events);
  limiter on the output.

| Event | Sound |
|---|---|
| New TCP flow (SYN) | short pluck, pitch = port mapped onto the scale |
| Flow termination (FIN) | the same tone a fourth lower, quieter |
| RST | dissonant short blip |
| DNS query | bell (FM bell), pitch = hash of the name |
| Packet burst of one flow (> N packets in 30 ms) | trill (alternation of two neighboring tones) |
| Total encrypted throughput | background pad, filter cutoff = Mbit/s |
| Plaintext throughput | gentle arpeggio |
| Broadcast / ARP | "splash" with stereo spread |
| Disk read | hi-hat (filtered noise) |
| Disk write | low tom/kick, flush = cymbal |
| Silence longer than 5 s | cricket (heartbeat, the system is alive) |
| Anomaly | earcon: descending triplet of tones + distortion |

Stereo: incoming left, outgoing right (or according to the pane where the event is).
Implementation: `cpal` + our own small synthesizer (oscillators, ADSR, FM, noise,
one-pole filters, light reverb). Audio thread without allocations, events via a
lock-free queue.

---

## 5. Architecture

### 5.1 Workspace

```
bitfrost/
  crates/
    bitfrost-core/     # event types, classifier, entropy, flow table, L2-L7 parsers
    bitfrost-probe/    # capture: AF_PACKET / pcap, eBPF (aya), WiFi monitor, diskstats
    bitfrost-ebpf/     # eBPF programs (no_std), built via aya-build
    bitfrost-proto/    # network format probe -> viewer (postcard + lz4)
    bitfrost-view/     # wgpu renderer, scenes, layout, HUD, audio
    bitfrost/          # binary: subcommands run, probe, view, snapshot, bench, demo
  assets/             # font (OFL), WGSL shaders
  config/bitfrost.example.toml
```

### 5.2 Run modes

- `bitfrost run` – everything in one process (local capture + display).
- `bitfrost probe --listen 0.0.0.0:7700 --token-file /etc/bitfrost/token` –
  probe only (Linux, typically as a systemd service with capabilities).
- `bitfrost view --connect host:7700` – viewer only, no privileges
  (Linux and Windows). Multiple probes can be connected at once (each = a source).
- `bitfrost demo` – synthetic traffic generator for all classes.
- `bitfrost replay file.pcap [--speed 2.0]` – replay of a recording.
- `bitfrost snapshot --scene rain --demo --size 1920x1080 --out x.png`.
- `bitfrost bench file.pcap` – measures the classifier (pps, ns/packet).

Probe/viewer authentication: shared password/token (HMAC-SHA256
challenge-response), optionally TLS via rustls. No SSH keys.

### 5.3 Capture (probe)

- Linux: AF_PACKET with TPACKET_V3 mmap ring (zero-copy, blocks), optionally
  PACKET_FANOUT for multiple threads. Default snaplen 512 B (enough for headers,
  signatures and the entropy sample), 4096 B for the few packets that carry names or
  credentials further back (`bitfrost_core::snap`: ClientHello, HTTP heads including the
  WebDAV and REST methods, DNS over UDP; command lines of FTP, mail and Telnet fit in 512 B). Flows marked for reconstruction (plaintext
  HTTP with an image) – a second socket with full snaplen and a BPF filter for those only.
- Portable fallback and Windows: the `pcap` crate (libpcap / Npcap), immediate
  mode, large buffer.
- WiFi monitor: pcap on the monitor interface, parsing radiotap + 802.11.
- Promiscuous mode optional per interface.

### 5.4 Hot path (per packet)

1. Parse L2-L4 zero-copy (our own or `etherparse` without allocations).
2. Lookup in the flow table (open addressing, 5-tuple hash, 256k slots,
   LRU eviction, no Mutex – one table per capture thread).
3. If the flow has no L7 verdict yet and the packet is among the first ~4 in its direction:
   signatures + parsers, store the verdict and extracted strings.
4. Entropy/chi-squared on the sample (every N-th packet of the flow, not every one).
5. Create an `Event` (fixed structure ~32 B) and send it into an SPSC ring
   (`rtrb`). When the ring is full, drop the event, but the counters (atomic,
   per class/interface) are always exact.
6. Strings (DNS, SNI, device names) go through a separate channel with rate limiting
   and deduplication (the same string at most once per 10 s).

```rust
#[repr(C)]
struct Event {
    ts_ns: u64,
    flow_id: u32,
    len: u16,
    src_port: u16,
    dst_port: u16,
    source_id: u8,   // interface / disk / wifi
    kind: u8,        // TCP, UDP, ICMP, ARP, DISK_R, DISK_W, WIFI_BEACON...
    l7: u8,          // DNS, TLS, QUIC, SSH, WG...
    class: u8,       // PLAIN_TEXT, ENCRYPTED... (ch. 2.3)
    flags: u8,       // SYN, FIN, RST, dir, anomaly
    entropy: u8,     // 0-255 = 0-8 b/B
    sample: [u8; 8], // a few payload bytes for rain glyphs / bytemap
}
```

### 5.5 Viewer

- `winit` + `wgpu` (Vulkan on Linux, DX12 on Windows, Metal should it ever happen).
- Every frame: take new events from the ring, aggregate (under heavy traffic
  packets become flows and flows become density), upload at most X spawns per frame
  to a GPU buffer (default 20k).
- Particles live on the GPU: storage buffer, update in a compute shader, drawing
  instanced (one draw call per shape type). The CPU never touches individual
  particles.
- Glyphs: MSDF atlas generated at build time (or at runtime via `fontdue` into an
  atlas), a font with katakana under the OFL (e.g. M PLUS 1 Code – verify the license).
- Layout: split tree (H/V split, ratios), each leaf = pane
  { sources, scene, filter }. Presets 1, 2, 3 (1 large + 2 small), 2x2, 3x3.
  Storable in TOML, hot reload on file change.
- Fullscreen: borderless fullscreen via winit, monitor selection, F11.
  Optionally one pane per monitor.
- No blocking I/O in the render thread.

### 5.6 Software render (fallback)

wgpu can run on the CPU (Mesa llvmpipe/lavapipe on Linux, WARP on Windows).
When the adapter reports type CPU, enable the `lite` profile: render at half
resolution + upscale, no bloom and trails, max 5k particles, 30 fps, scenes Rain,
Orbit and HUD. The goal is not to look the same, only to run.

---

## 6. Performance (measurable targets)

- Probe: >= 1 Mpps of classified packets per core; 1 Gbit/s without loss
  at snaplen 512; under normal office traffic (100 Mbit/s) < 10 % of
  one core.
- Classifier: median < 150 ns/packet (measured by `bitfrost bench`).
- Viewer: 4K@60 on an integrated GPU (Intel Xe / AMD Radeon iGPU) with 2x2
  panes; 144 Hz on a dedicated GPU; GPU frame time < 6 ms.
- Packet -> pixel latency < 50 ms.
- Startup to first frame < 1 s, RAM < 300 MB.
- `F3` overlay: fps, CPU/GPU frame time, events/s, dropped events,
  active particles, adapter.

---

## 7. Permissions and deployment

- Never run the whole GUI application as root.
- Packages (v0.10): the .deb / .rpm post-install scripts run
  `setcap cap_net_raw,cap_net_admin+ep /usr/bin/bitfrost` and explain a
  failure; the AppImage cannot carry capabilities (demo and replay only).
- Local mode: `setcap cap_net_raw,cap_net_admin,cap_bpf,cap_perfmon+ep`
  on the binary (the README will describe it), or:
- Recommended: `bitfrost probe` as a systemd service with
  `AmbientCapabilities=CAP_NET_RAW CAP_NET_ADMIN CAP_BPF CAP_PERFMON`,
  the viewer as a regular user connected via a unix socket or TCP.
- Ship `packaging/bitfrost-probe.service.example` and
  `config/bitfrost.example.toml` (the configuration is shipped in the package only as
  .example, so that updates do not overwrite it).

---

## 8. Privacy

The screen hangs in the office, so it also shows colleagues' traffic. Levels (`P` cycles
lab / office / stealth / promo, default set in the config under `[privacy] level`):

- **lab (0):** everything visible, including images at full resolution (only for your own network).
- **office (1, default):** domain and device names yes, payload only as glyphs,
  reconstructed images as a mosaic of at most 16x16 blocks, nothing is stored.
- **stealth (2):** no readable strings, only colors, shapes and numbers.
- **promo:** for filming videos: realistic-looking but fake identifiers (see 8.1).

Nothing is stored on disk, except for explicitly enabled pcap recording.

### 8.1 Promo mode

- **IPv4:** `promo_ip = "partial"` keeps the first two octets and fakes the last two;
  `"full"` replaces the whole address (private stays private-looking, public stays
  public-looking). **IPv6** analogously.
- **MAC:** keeps the vendor prefix (OUI), the rest is fake.
- **Local names** (mDNS, DHCP, NetBIOS, SMB shares and file paths) are replaced with
  plausible generic names; the file extension is kept.
- **Public domains** (SNI, DNS): `promo_domains = "keep"` (default) or `"fake"`.
- **URLs:** the host follows the rules above; the path is always faked (it names
  files and may carry private data), query and fragment are dropped.
- **Free text** (banners, protocol messages): IP and MAC literals and local names
  found in it are replaced as well.
- The mapping is deterministic within a run (HMAC with a random key kept only in
  memory, never on disk), so the same real value always gets the same fake one.
- The real value must not appear anywhere (ticker, labels, info card, F3,
  screenshots, video recording).
- Raw payload bytes in the rain are shown as hex/katakana, as in stealth.
- The HUD shows a small PROMO badge, also when the HUD is hidden (truthfulness: the
  viewer knows identifiers are altered).
- Test: replaying the fixture capture in promo mode, no real IP, MAC or local name
  appears in any rendered text (`crates/bitfrost-view/tests/promo.rs`).
- Config keys under `[privacy]`: `level`, `promo_ip`, `promo_domains`.

---

## 9. Controls and configuration

### 9.1 Keys

| Key | Action |
|---|---|
| F11 / F | fullscreen |
| Tab | switch active pane |
| 1-8 | scene of the active pane (the README lists the scenes built so far) |
| V / D | trigram cube: filter / one cube or LAN and Internet side by side |
| O | topology map: Internet grouped by provider (AS) / owner / top-level domain |
| G | grid / layout: cycle layout presets |
| L | legend of the active scene |
| ? / F1 | help overlay with all keys grouped by purpose |
| F2 | switch UI language (en, cs, ja, de, zh-CN, es) |
| Z | active pane to full screen and back |
| S | source of the active pane (cycle) |
| M | sound on/off, `+`/`-` volume |
| P | privacy level (cycle lab / office / stealth / promo) |
| H | HUD on/off |
| A | autopilot |
| Space | freeze (data keeps flowing into the counters) |
| F3 | performance overlay |
| F12 | screenshot to PNG |
| Esc / Q | quit |

Mouse: wheel = camera zoom, drag = rotate (Skyline, Tunnel), click on a
column/tower = flow detail (protocol, peer, volume, SNI).

### 9.2 Example configuration (`bitfrost.example.toml`)

```toml
[general]
language = "en"           # en | cs | ja | de | zh-CN | es
autopilot = false
profile = "auto"          # auto | full | lite

[privacy]
level = "office"          # lab | office | stealth | promo
promo_ip = "partial"      # partial | full
promo_domains = "keep"    # keep | fake

[[source]]
id = "lan"
kind = "net"
iface = "enp3s0"
promisc = false

[[source]]
id = "wifi"
kind = "net"
iface = "wlp2s0"

[[source]]
id = "nvme"
kind = "disk"
device = "nvme0n1"

[[source]]
id = "srv"
kind = "remote"
connect = "10.0.0.5:7700"
token_file = "~/.config/bitfrost/token"

[layout]
preset = "2x2"
panes = [
  { source = "lan",  scene = "rain" },
  { source = "wifi", scene = "skyline" },
  { source = "nvme", scene = "orbit" },
  { source = "srv",  scene = "bytemap" },
]

[audio]
enabled = true            # false or --mute: start muted
volume = 0.5
scale = "minor_pentatonic"
bpm = 112
```

### 9.3 CLI

`bitfrost --help` must list all subcommands from 5.2, and `bitfrost watch`
(the Watcher without a window, see 2.7). `bitfrost list`
lists available interfaces, disks and adapters with monitor mode support.

### 9.4 Snapshot

`bitfrost snapshot` renders N frames offscreen (wgpu without a window) and saves
the last one to PNG. It lets the agent and CI check that the scenes draw something.

---

## 10. Tests

- Test the L2-L7 parsers on pcap fixtures in `tests/pcap/` (generate
  your own, no third-party captured private recordings). For QUIC Initial use the
  test vectors from RFC 9001 Appendix A.
- Entropy/chi-squared: tests on random data, text, gzip, JPEG.
- Parser fuzzing (`cargo fuzz`) – parsers must not panic on any input.
- Benchmarks (`criterion`) for the classifier.

---

## 11. Milestones

| M | Content | Output to check |
|---|---|---|
| M0 | Workspace, winit+wgpu window, fullscreen, synthetic generator (`demo`), Rain scene with glyphs and bloom, HUD, F3 overlay, `snapshot` | `bitfrost demo` can be run and clicked through |
| M1 | AF_PACKET capture + pcap fallback, L2-L4 parsing, flow table, entropy/chi-squared, class colors, `replay`, `bench`, `list` | Rain on a real interface, numbers from `bench` |
| M2 | L7: DNS, TLS (SNI/ALPN/JA4/ECH), QUIC Initial, SSH, HTTP, mDNS/SSDP/DHCP, WireGuard/IPsec/OpenVPN; string ticker | ticker shows real names |
| M3 | Scenes Skyline, Tunnel, Bytemap; layouts, panes, TOML config + hot reload, keys | 2x2 screen with different scenes |
| M4 | Disks: eBPF (aya) block + VFS sampling, diskstats fallback, Orbit scene | orbit reacts to `dd` / copying |
| M5 | Sound: synthesizer, mapping from ch. 4, trills, limiter | `M` turns on the traffic music |
| M6 | WiFi monitor mode + Air scene | starry sky of surrounding networks |
| M7 | Separate probe and viewer, token auth, systemd unit, setcap | viewer without privileges, probe on a server |
| M8 | Windows build (viewer + Npcap capture), `lite` profile / SW render | `.exe`, runs on llvmpipe/WARP |
| M9 | Image reconstruction from HTTP (mosaic), MJPEG, anomalies + glitch + earcons, autopilot | autopilot all night without memory leaks |

After M0, stop and wait for feedback on the look before continuing.

---

## 12. Inspiration (similar projects)

- **wirematrix** – matrix screensaver pouring out encoded packets.
- **netrain** (Rust, terminal) – matrix rain + port scan and SYN flood detection.
- **NetRain** (iresil, C++/CLI) – code rain driven by network traffic.
- **Peep – The Network Auralizer** (LISA 2000) – network sonification with natural
  sounds, heartbeat crickets.
- **driftnet** – extracts images (JPEG/GIF) and MPEG audio from TCP flows.
- **binvis.io, cantor.dust, Veles** – visualization of binary data with a Hilbert
  curve and entropy.
- **Logstalgia, Gource** – OpenGL visualization of logs/repositories as a game.
- **InetVis** – 3D scatter plot of traffic (IP x port), good for scans.
- **EtherApe, tnv, NetGrok** – graphs of hosts and flows.
- **bpftrace biosnoop/biolatency** – source of inspiration for disk eBPF probes.
