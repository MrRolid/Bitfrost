# Bitfrost – progress log

> **Rule for all commits from v0.10.0 on:** every commit goes to the public `master` of
> https://github.com/MrRolid/Bitfrost. English only (code, comments, docs, commit messages).
> Author and committer: Martin Vorel <martin@vorel.eu>. No Co-Authored-By or any other
> co-author or tool attribution.

Current milestone: **v0.12.0-rc1 – unencrypted logins and DNS tunnels** (2026-12-22), a
pre-release. The latest normal release is v0.11.0 – kiosk mode (2026-12-21).
v0.10.0 (2026-12-06) is the first public release; the private development history (all rc
tags before it) is archived in a separate private repository.

Translations: `cs` is written by hand; **`de`, `es`, `ja` and `zh-CN` are machine translations
awaiting native review**. `assets/i18n/REVIEW.md` lists the message ids added or changed in
each release since the first translated set.

## Running

```sh
cargo build --release
./target/release/bitfrost list                          # interfaces, disks, WiFi, permission status
./target/release/bitfrost run --iface eth0              # live capture (more -i = more sources)
./target/release/bitfrost replay capture.pcap --speed 2  # play back pcap/pcapng into the window (--loop)
./target/release/bitfrost bench capture.pcap             # pps, ns/packet, median, p99
./target/release/bitfrost gen-pcap --out synth.pcap --seconds 60   # synthetic capture
./target/release/bitfrost demo                          # synthetic generator (home profile), F11/F fullscreen
./target/release/bitfrost demo --profile office         # the previous, busier generator
./target/release/bitfrost snapshot --replay tests/pcap/office.pcap --out x.png
./target/release/bitfrost snapshot --scene rain --demo --size 1920x1080 --out x.png
./target/release/bitfrost snapshot --scene planetarium --scan --frames 600 --out x.png   # also: collider
./target/release/bitfrost demo --mute                   # start muted (sound is on by default, M toggles)
./target/release/bitfrost audio-render --demo --seconds 60 --out x.wav   # offline audio to WAV
./target/release/bitfrost audio-render --replay capture.pcap --scale dorian --bpm 96 --out y.wav
./target/release/bitfrost demo --traffic 1             # demo traffic 0 silence · 1 calm · 2 normal · 3 busy
./target/release/bitfrost snapshot --demo --traffic 0 --frames 600 --check-still --out x.png  # silence test
./target/release/bitfrost audio-render --empty --seconds 20 --out silence.wav  # only the cricket may sound
./target/release/bitfrost --kiosk                       # lobby screen (also: demo --kiosk, run --kiosk)
./target/release/bitfrost snapshot --kiosk --demo --profile office --frames 620 --sequence 540,20 --out k.png
./target/release/bitfrost snapshot --kiosk --demo --profile office --local-time 23:30 --out night.png  # quiet hours
./target/release/bitfrost snapshot --demo --menu kiosk --out menu.png          # Settings → Kiosk mode
```

Sound keys: **M** toggles on/mute, **+ / −** volume in 10 % steps. Configuration: the `[audio]` section
in `~/.config/bitfrost/bitfrost.toml` or `--config file` (see `config/bitfrost.example.toml`);
the `--mute --volume --scale --bpm` flags take precedence.

Building on Linux needs ALSA for sound (`libasound2-dev` because of pkg-config). Without it:
`cargo build --release -p bitfrost --no-default-features` (no live sound, `audio-render` works).

### Permissions for `run` (SPEC 7)

Bitfrost never runs as root (under root `run` refuses to start). Give the binary capabilities
once and then run it as a regular user:

```sh
sudo setcap cap_net_raw,cap_net_admin+ep "$(command -v bitfrost)"
bitfrost run --iface eth0
```

`setcap` must be repeated after every new build or download of the binary and does not work on
`nosuid` partitions. Without the capability, `run` prints the exact `setcap` command with the binary path.
CAP_NET_ADMIN is only needed for `--promisc`.

Keys (M0): F11/F fullscreen · F3 performance overlay · H HUD · P privacy (0/1/2) ·
space freeze · B bloom · T trails · K scanlines · X CRT + chromatic aberration ·
F12 screenshot to PNG · Esc/Q quit. The other keys from 9.1 belong to M3+ (panels, scenes, sound).

## M0 – done

- [x] Workspace per SPEC 5.1 (`bitfrost-core`, `-probe`, `-ebpf`, `-proto`, `-view`, `bitfrost`),
      `assets/` (font, WGSL shaders), `config/bitfrost.example.toml`
- [x] Font M PLUS 1 Code Medium (SIL OFL 1.1, license in `assets/fonts/OFL-MPLUS1Code.txt`).
      The font has no half-width katakana, so full-width katakana is rasterized condensed into half a cell.
- [x] `bitfrost-core`: 32 B `Event` per 5.4, kind/l7/class/flags constants, visual classes
      and palette per 3.1, atomic counters, string de-dup/rate-limit (10 s), deterministic RNG
- [x] `bitfrost-probe`: SPSC ring (rtrb) + string channel, synthetic generator of all classes
      (plaintext, TLS, QUIC, VPN, SSH, media, unknown entropy, broadcast/ARP/mDNS/DHCP, ICMP,
      disk R/W + flush, anomalies: port scan, unknown MAC); deterministic for snapshot
- [x] Glyph atlas: fontdue → SDF (ASCII, katakana, Czech, symbols)
- [x] GPU particles: storage buffers, scatter + update in a compute shader, slot allocator,
      one draw call per shape type
- [x] Rain scene: column = flow, speed = throughput, glyphs from the actual sample bytes
      (ASCII / hex / mirrored katakana with flicker), white head for plaintext, strings as
      falling readable text; shapes 3.2 (solid cube / wireframe SYN, FIN breaking into sparks, RST red
      flash, UDP sphere, QUIC needle, TLS crystal with facets by flow age, VPN hexagon
      swallowing a shape, ICMP ring, ARP/broadcast wave); incoming from the top, outgoing from the bottom
- [x] Post-processing: HDR rgba16f, trails (feedback), dual-kawase bloom, ACES, scanlines,
      vignette, glitch on anomaly, CRT/CA (off by default) – all toggleable
- [x] HUD: source, pps, Mbit/s, IOPS, MB/s, class ratio bars (network / disk) + legend,
      ticker with typed text and cursor, anomaly log, privacy / freeze badge, key help
- [x] F3 overlay: fps, CPU and GPU frame time (timestamp queries, if the adapter supports them),
      events/s, dropped events, events from the ring/frame, active particles, flows, adapter
- [x] winit + wgpu window, borderless fullscreen F11/F, monitor selection, F12 screenshot
- [x] Binary: `demo`, `snapshot`; `run/probe/view/replay/bench/list` are stubs pointing to their milestone
- [x] `snapshot` verified on llvmpipe (1920×1080, 420 frames): ~43 % lit pixels
- [x] `cargo clippy --workspace --all-targets -- -D warnings` clean, 24 tests green

## M1 – done

- [x] `bitfrost-core::parse`: zero-copy L2–L4 parser with no allocations and no panics – Ethernet,
      VLAN/QinQ (2 tags), ARP, IPv4 (fragments), IPv6 (extension headers, fragments),
      ICMP/ICMPv6, TCP (flags, seq/ack, window), UDP; link types Ethernet, raw IP, Linux SLL/SLL2,
      BSD loopback; snaplen truncation is reported (`truncated`), on-wire length is preserved
- [x] `bitfrost-core::flow`: bidirectional 5-tuple key, 64-bit hash, open addressing in 8-way
      buckets (tags + times of one bucket in one cache line), per-bucket LRU, expiry of
      idle flows, 256k slots, lock-free and allocation-free after startup; RTT from the handshake
- [x] `bitfrost-core::entropy`: Shannon via a precomputed `c·log2 c` table (no float log
      in the hot path), thresholds 5 / 7.2 b/B scaled by the expected entropy of random data of the same length
      (short samples), chi-square (256 bins) as a z-score → encrypted vs compressed,
      printable-character ratio + UTF-8 (including Czech), magic bytes (JPEG, PNG, GIF, PDF, MP4,
      WebM, Ogg, gzip, zip, zstd, xz, bzip2, 7z); output class + confidence 0–255
- [x] `bitfrost-core::l7detect` (since M2 `app::detect`): only ports and signatures for the class color (TLS record, SSH banner,
      HTTP methods, QUIC long header, WireGuard types/lengths, ESP/AH; ports DNS, mDNS, SSDP, DHCP,
      NTP, NetBIOS, SMB, IPsec, OpenVPN, DoT). DNS/SNI/… parsers are M2.
- [x] `bitfrost-core::classifier`: hot path 5.4 – parse → flow → L7 on the first 4 packets
      of each direction (verdict cached on the flow) → class (a known protocol wins, otherwise
      entropy on every 8th packet of the flow after the first four) → `Event`; direction from the link layer,
      local addresses, or heuristics (private side / initiator); ARP as strings
      ("who-has … tell …") into the ticker
- [x] `bitfrost-probe::afpacket`: AF_PACKET + TPACKET_V3 mmap ring directly via libc (32× 1 MiB
      blocks, retire 20 ms), snaplen 512 via a single-instruction BPF `ret #512`, optional promisc,
      multiple interfaces in one thread (poll), direction from `sll_pkttype`, no duplicates on loopback,
      kernel-dropped packets (PACKET_STATISTICS) in the F3 overlay. No libpcap.
- [x] `bitfrost-probe::pcap`: reading pcap (both endiannesses, µs/ns) and pcapng (SHB of both endiannesses,
      IDB with `if_tsresol`/`if_tsoffset`, EPB, SPB, PB, unknown blocks skipped) in pure Rust,
      streaming; writing pcap (ns) and pcapng for fixtures
- [x] `replay` (window, `--speed`, `--loop`, long gaps shortened to 1 s), `bench`, `list`,
      `run --iface X` (repeatable; without `--iface` the interface with the default route), `gen-pcap`,
      `snapshot --replay file`
- [x] Fixtures `tests/pcap/` (office.pcap, two-ifaces.pcapng, cooked-sll2.pcap) are generated by
      `bitfrost_probe::fixtures` – only documentation/private addresses and reserved domains; a test checks
      that the files match the generator (`BITFROST_REGEN_FIXTURES=1` regenerates them)
- [x] Tests: parsers, flow table (LRU, expiry), entropy (random data, text, gzip, deflate,
      JPEG, binary structure, short samples), classifier, pcap/pcapng round-trip, classes over
      fixtures; proptest – parser + classifier on random and mutated frames (4000 cases),
      entropy, pcap reader on corrupted files (2000 cases); nothing panics
- [x] Live capture verified without sudo in an unprivileged user+net namespace (`unshare -rn`,
      test `afpacket::tests::live_loopback`, `--ignored`): ring, BPF snaplen, on-wire length, sample
- [x] Window verified under Xvfb (`replay --loop --overlay`) – which also exercises the M0 window path for the first time
- [x] Rain: a flow without payload (handshake, scan) draws hex from header fields instead of a column of zeros
- [x] `cargo clippy --workspace --all-targets -- -D warnings` clean, 71 tests green (+1 ignored live)

### Numbers from `bench` (the build VM, Xeon E5-2673 v4 @ 2.3 GHz, KVM)

File `gen-pcap --seconds 120 --rate 4`: 127 872 packets, 4 538 flows, snaplen 512.
Three consecutive runs:

| | run 1 | run 2 | run 3 |
|---|---|---|---|
| throughput (1 core) | 3,22 Mpps | 4,31 Mpps | 5,08 Mpps |
| mean | 310 ns | 232 ns | 197 ns |
| median | 276 ns | 159 ns | 202 ns |
| p99 | 2,30 µs | 1,80 µs | 1,88 µs |
| L2–L4 parse only | 168 ns | 102 ns | 102 ns |

Target ≥ 1 Mpps met. The median < 150 ns target cannot be verified here: the machine is also running
another CPU-heavy process (≈15 cores, saturating the 16 MiB L3) and load is 22–34, so the numbers fluctuate
by tens of percent. Needs to be measured on an idle machine.

## M2 – done

- [x] `bitfrost-core::app` – L7 parsers, all on top of a safe reader (`app::rd`, no unchecked
      indexing), results to the ticker via `StringEvent`:
  - DNS (queries, answers A/AAAA/CNAME/PTR/SRV/TXT, NXDOMAIN…, name compression with loop
    protection), DNS over TCP, mDNS (devices and services: "Printer 2F (ipp)", "host › IP"), LLMNR,
    NetBIOS-NS (name decoding, query/registration/response)
  - TLS ClientHello: SNI, ALPN, offered version (supported_versions), PQ (X25519MLKEM768 0x11ec),
    ECH (0xfe0d – real and GREASE ECH look the same, shows "ECH" and the outer SNI),
    JA4 per the FoxIO specification (GREASE removed, sorting, sigalgs, ALPN hex fallback);
    ServerHello: negotiated version (reported when lower than offered)
  - QUIC Initial v1 (RFC 9001) and v2 (RFC 9369): keys from DCID (HKDF), header protection removal
    (AES-ECB), AES-128-GCM, coalesced packets in a datagram, CRYPTO frames reassembled by offset
    across multiple Initials and in any order (Chrome "chaos protection"), JA4 with "q"
  - SSH banner, HTTP (request line, Host, Content-Type, Content-Length, response), SSDP
    (NOTIFY/M-SEARCH/response, device type), DHCPv4/v6 (type, hostname/FQDN, vendor class,
    assigned address), WireGuard (message types), IKEv1/IKEv2 (UDP 500 and 4500 with non-ESP marker),
    OpenVPN (control message opcodes), FTP/SMTP/POP3/IMAP banners
- [x] File names – new string kind `file` with data direction (to us / from us, relative to the local
      station) and peer, e.g. `to-us · 192.168.1.5 · \\nas\data\contracts\lease.pdf`:
  - SMB2/3: share path from TREE_CONNECT, name from CREATE paired via MessageId with the FileId
    in the response, direction from READ/WRITE (each file and direction once), compound/related operations
    (FileId FF…), SMB3 transform header → only "SMB encrypted"
  - NFSv3 (LOOKUP → handle → READ/WRITE, CREATE) and NFSv4 COMPOUND (PUTROOTFH/PUTFH/LOOKUP/
    LOOKUPP + OPEN, direction from share_access), RPC over TCP with record marking and over UDP
  - FTP (CWD/CDUP/RETR/STOR/APPE/STOU), rsync daemon (module, `--server`/`--sender`),
    HTTP URL (GET = towards the requester; POST/PUT/PATCH = the opposite)
- [x] **Snaplen 512 vs. large handshakes** – chosen approach: a conditional classic BPF program
      (`bitfrost-core::snap`) + ClientHello reassembly in the probe.
  - BPF returns a longer snaplen (4096) only for: TCP payload starting with a TLS handshake record
    (`16 03`); client → 443/853/8443 segments that do not start with a TLS record and are shorter than
    1200 B (the rest of a split ClientHello – not full segments of large application records);
    SMB2 TREE_CONNECT/CREATE; starts of HTTP requests and responses; UDP DNS/mDNS/LLMNR/NBNS/SSDP/
    DHCP/IKE; QUIC v1/v2 Initial (long header + type + version). NFS calls get 1024.
    Everything else (bulk data) stays at 512 → ring load as in M1.
  - Why not "higher snaplen for the first packets of a flow": classic BPF has no flow state (that would need
    an eBPF map, M7) and a second socket with full snaplen would copy everything. Deciding by
    packet content is stateless, cheap, and also covers flows whose start we saw mid-stream.
  - TCP: `HelloBuf` reassembles handshake records by sequence numbers (≤ 16 KiB, ignores
    retransmissions, a gap or truncation = stop without hallucinating). QUIC: `CryptoBuf` by offsets.
  - Every load instruction is preceded by a length check (otherwise the kernel would drop the packet).
    `snap_policy` is an independent mirror in Rust; tests run the BPF program in an interpreter and check
    agreement with the policy and that no packet (not even truncated/corrupted) returns 0.
  - Verified on the kernel: `live_loopback` in `unshare -rn` with a base snaplen of 128 B finds the SNI of a
    PQ ClientHello (TCP) and of a ClientHello split across two QUIC Initials.
  - Note: with TSO/GRO, AF_PACKET sees a locally outgoing ClientHello as one large "packet"; splitting
    into two segments happens for incoming ones (server on the station, mirror port) – both covered.
- [x] Flow record (`FlowRecord`, fixed size, no allocation) – a third rtrb ring next to events
      and strings (`Feed::pop_flow`, counters flows_total/dropped): on flow creation, on L7 change and on
      finding a name (SNI/DNS/file/URL/hostname), with local and remote IP (v4/v6) and ports.
      The classifier emits output via the `Output` trait (`process_with`); `process` with a closure remains.
- [x] L7 engine: state only for flows that need it (TLS/QUIC reassembly, SMB/NFS handle maps,
      FTP directory, rsync module), bounded map (8192, expiry); once the handshake is complete
      (`deep_done`) the engine is no longer called for the flow – bulk data costs nothing extra
- [x] Viewer: map (source, flow_id) → record with 120 s expiry (active flows are refreshed,
      a record without a name does not erase a name); for 3.2 shapes, labels only on the N=6 most prominent flows by
      throughput whose shape is currently on screen: remote IPv4 octets stacked (IPv6
      last two groups), below that `:port protocol` and the name (paths truncated from the left). Shape position
      is computed analytically (shapes without drag, `y0 + vy·t`), a label does not jump to a new
      shape until the old one disappears, labels do not overlap. Key **I** toggles them.
- [x] Privacy: level 2 hides IPs and names in labels (leaving `:443 tls`); in the ticker and rain,
      strings (names, files) are masked as before; levels 0 and 1 show them
- [x] Demo (synth) also sends flow records (documentation addresses), so labels are visible
      in `demo`/`snapshot` too
- [x] Fixtures: generator extended with a PQ ClientHello split into two segments (correct seq),
      encrypted QUIC Initials v1/v2 across two datagrams, ServerHello, DNS CNAME/NXDOMAIN/AAAA,
      mDNS announcements, LLMNR, NBNS, DHCP with hostname + ACK, SMB (including encrypted), NFSv3/v4, FTP, rsync,
      HTTP POST, IKEv2, OpenVPN; writing truncates packets per `snap_policy` (like live capture);
      `tests/pcap/*` regenerated
- [x] Tests: vectors from RFC 9001 A.1–A.3 and RFC 9369 (keys, client and server Initial →
      SNI example.com, ALPN "alpn", ServerHello), JA4 reference vector
      `t13d1516h2_8daaf6152771_e5627efa2ab1`, parsers individually, end-to-end through the classifier
      (split PQ hello, QUIC across 3 Initials, SMB with direction, DNS+HTTP), the fixture test checks
      all kinds of strings and records; fuzz (proptest): all parsers on random
      and mutated valid messages, engine with random protocols/directions/lengths, BPF ×
      policy agreement, classifier with L7 payloads truncated as by snaplen – nothing panics
- [x] `cargo clippy --workspace --all-targets -- -D warnings` clean, 122 tests green
      (+1 ignored live, run in `unshare -rn`)

### Bench M2 vs M1 (the build VM, alternating back to back, same file)

`gen-pcap --seconds 120 --rate 4`: 136 275 packets, 4 100 flows (the synthetic data is rich in
handshakes: one new flow per ~33 packets). The machine was loaded (load 27–47, another CPU-heavy process), so absolute
numbers fluctuate; the comparison is from runs right after each other.

| | M1 (run 1/2/3) | M2 (run 1/2/3) |
|---|---|---|
| throughput (1 core) | 2,79 / 3,38 / 3,26 Mpps | 2,28 / 1,52 / 2,46 Mpps |
| median | 257 / 207 / 161 ns | 236 / 199 / 192 ns |
| p99 | 2,6 / 2,4 / 2,2 µs | 7,1 / 6,4 / 5,9 µs |

The median does not change (the L7 engine is not called for bulk data after the handshake). The cost is borne by the first packets
of a connection – measured per protocol: QUIC Initial ~17 µs (HKDF + AES-GCM + JA4; keys are derived
once per flow), TLS handshake packet ~4,5 µs (reassembly, parse, JA4 = 2× SHA-256, strings).
Broadwell has no SHA-NI. On real traffic (tens of new TLS connections per second) this is
a fraction of a millisecond per second.


## M5 – done (sound, SPEC ch. 4)

- [x] New crate `bitfrost-audio`: custom synthesizer with no dependencies besides cpal
  - DSP (`dsp.rs`): xorshift noise, one-pole LP/HP, ADSR (linear attack, exponential decay
    and release, minimum edge 1,5 ms), polyBLEP saw, table sine, FM, light stereo reverb
    (4 comb + 2 allpass per channel, Freeverb tuning), look-ahead limiter (min-hold + boxcar over
    1,5 ms, ceiling −1 dBFS, no overshoot), equal-power panning
  - instruments: SYN pluck (2-op FM), FIN (same tone a fourth lower, half volume), RST
    (minor second through saturation), DNS/mDNS FM bell, trill (alternating adjacent degrees
    with glide), splash (filtered noise with falling cutoff, sweeps across stereo), hi-hat (noise through
    2× HP 7 kHz), tom (sine with pitch sweep), cymbal (noise + ring), cricket (3 sin² pulses),
    earcon (descending triplet on eighths, saturated saw), file (tone pair: to us rises,
    from us falls), arpeggio
  - pad: 3 chord tones × 2 detuned saws, 2× one-pole LP, cutoff logarithmic by encrypted
    throughput (0,01 Mbit/s → 180 Hz, 1 Gbit/s → 5 kHz), chord changes every two bars
  - arpeggio by plaintext throughput (quarters / eighths / sixteenths)
- [x] Musical rules: everything on a sixteenth grid (default 112 BPM), notes only from the scale (minor
      pentatonic, Dorian, Phrygian; FIN snaps down to the scale), SYN/FIN pitch from the service
      port, bell from the name hash, stereo: incoming left, outgoing right
- [x] Max 24 voices; overload: pending hits form a reservoir (32), per step max 4 new notes
      and max 1 note per kind (2 plucks), higher priority first (earcon > cricket > file >
      RST > bell …), random among equals; duplicates are merged; a full pool steals the quietest
      less important voice with a 3 ms fade
- [x] Audio thread without allocations or locks: `Synth::new` preallocates everything, messages from the render thread
      via rtrb (1024), the cpal callback only does `pop` + `render` + format conversion (f32/i16/u16/i32/
      f64/u8, mono/stereo/multichannel). Test with a counting allocator: 21 s of sound at 24 voices and
      80 000 messages = 0 allocations. Synthesis cost ~8 % of one core at full polyphony (the build VM,
      load 28)
- [x] Mapping (`map.rs`, render thread): SYN without ACK → pluck, FIN (once per flow) → FIN, RST →
      blip, DNS/mDNS strings → bell (same name at most once per 1 s), burst > 24 packets of a flow within
      30 ms (packet times from the probe) → trill (1× per 2 s per flow), ARP/broadcast → splash, disk
      read/write/flush → hi-hat/tom/cymbal (sum of operations, spacing 0,12 / 0,5 / 3 s, volume
      by count), string "file to-us/from-us" → tone pair, anomaly (string or flag)
      → earcon (1× per 2 s), silence > 5 s → cricket every 5 s; throughput 10× per second
- [x] Output via cpal 0.18 (ALSA; on Windows the default cpal host is WASAPI). The device is only
      probed at startup (`default_output_config`), the stream is opened on first enable. Without a device
      nothing crashes – HUD "sound: no device"; verified on the build VM (card without PCM, user not in
      the audio group) in a window under Xvfb with `--sound`. Stream error at runtime → "sound: device error"
- [x] Controls: muted by default, M, +/−, status in the HUD top right next to privacy, key help
      updated; `[audio]` (enabled, volume, scale, bpm) is read from the config (`toml` crate,
      range validation, unknown keys = warning); M3 will finish the rest of the config and hot reload
- [x] `bitfrost audio-render --demo|--replay file --seconds N --out x.wav`: the same mapper
      and synthesizer, simulated time at 60 frames/s, WAV 16 bit 48 kHz stereo with TPDF dither,
      50 ms tail at the end of the file; prints statistics (hits, merged, sampled, notes by
      kind, peak, RMS, L/R, NaN, max envelope step) and fails on NaN, clipping or silence
- [x] The demo generator sends HTTP requests as lines "file to-us/from-us · peer · GET url"
      (like the real engine from M2), so the file tone pairs are heard in the demo too
- [x] Tests (24 new): DSP (envelope continuous and ends, limiter never above ceiling, LP attenuation),
      scales and grid, every sound audible, finite, below ceiling and decays; notes on the grid;
      overload sampled and polyphony ≤ 24; mute without a jump; scale changes pitches; mapper (TCP
      lifecycle with direction, burst, disk + throughput + silence, strings); on `audio-render`:
      demo 40 s (not silent, no NaN, peak < 0 dBFS, envelope never faster than the 1,5 ms edge,
      file edges silent, both channels, all mappings sound except the cricket), all scales
      and tempos, replay `office.pcap` + WAV round-trip; no allocations; proptest synth (NaN, ∞,
      extremes in messages) and mapper (random events and strings); config `[audio]`
- [x] `cargo clippy --workspace --all-targets -- -D warnings` clean, 146 tests green
      (+1 ignored live)

Sample: `bitfrost-m5-demo-60s.wav` on the m5 pre-release (`audio-render --demo --seconds 60`, default
settings): 981 notes per minute, peak −6,2 dBFS, RMS −24 dBFS, max 24 voices.

## M3a – done (truthfulness principle, SPEC 3.0 → SCENES.md 0.1)

- [x] SPEC.md ch. 3.0 "Truthfulness principle" referencing SCENES.md 0.1 (applies to all scenes
      and sound)
- [x] Neither `rain.rs` nor the shaders contain any random number anymore; `RainSim` has no rng or seed.
      Flows are distinguished only by an identity hash (`ident(flow_id)`), quantities come from data:
  - drop: speed = time to cross the panel from flow throughput (5,5 s for a trickle → 1,2 s for
    ~10 MB/s) × a fixed factor 0,92–1,08 from the hash; trail from the packet count since the last drop and the sample
    length; brightness from volume (B/s, log); always starts at the top (hash shifts by 0–3 rows); interval
    without randomness, at most 1,2 s
  - FLICKER removed (shader and flag): glyphs are packet bytes and change only with a new drop;
    privacy 2 draws text as a static drop without readable text
  - text drop: speed from text length (~6 s across the panel, longer goes faster), start and a slight
    speed difference from the hash of flow and text
  - `free_column(flow_id)`: column = hash % column count, occupied → linearly the next free one,
    nothing free → the longest inactive
  - ARP wave: amplitude from the number of broadcasts in the last second, phase from the flow hash
  - ICMP ring: position from the flow hash (= IP pair), size from packet length; echo request
    expands, echo reply contracts (new mode `RING_IN`), other types a quick expanding
    pulse. ICMP type/code is now carried in `Event.src_port` (`type << 8 | code`), previously it was dropped.
  - shapes: every N-th packet of a category (`sampling.rs`, see below); orientation and rotation axis from the hash,
    spin speed ∝ log(flow pps); vertical speed from throughput; column side from the hash
  - FIN/RST sparks: count `4 + 3·log2(1 + pakety toku)` (6–28), speed from flow volume (log),
    angles evenly spaced from a start angle from the hash; inner/outer circle alternating (not random)
  - VPN hexagon: tilt from the hash, rotation ∝ flow spin
- [x] Honest sampling (`bitfrost-view/src/sampling.rs`): categories data shapes (16/s),
      SYN/FIN/RST (14/s), ICMP (2,5/s), anomalies (6/s). N is computed from the rate over the last
      second and rounded to a readable number (1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25 … 500);
      a burst raises it immediately, without traffic it falls to 1:1. HUD top right: "shown 1:100
      (SYN/FIN 1:20)", not shown at 1:1.
- [x] Demo `--traffic 0..3` (0 silence: no new flows nor scan/flush/unknown MAC, running flows
      end within 0,5 s, TCP with FIN; 1 calm ×0,3; 2 normal – default; 3 busy ×2,5). Works
      in `demo`, `snapshot` and `audio-render`.
- [x] Automatic silence test (`crates/bitfrost-view/tests/truth.rs`, llvmpipe):
  - traffic 0, 10 s of simulation → over the next 1 s not a single pixel changes, no live particle
  - the same input twice → byte-identical PNG
  - CLI: `snapshot … --check-still` (on a difference also saves the previous frame `*.pred.png`)
- [x] Sound:
  - pad chord by the dominant traffic category (web/TLS · tunnel · plaintext · media · disk,
    bytes over ~2 s, 30 % hysteresis), changes only on a change and only at a bar boundary; previously every
    two bars regardless of data (`Msg::Level` carries `dominant`). 1 change in 60 s of demo (the demo has
    a steady traffic mix; `audio-render` prints the number of changes).
  - the cricket always has the same pitch (previously time-based)
  - `audio-render --empty`: nothing except the cricket, digital zero until the first cricket (test
    `empty_input_is_silent_except_the_cricket`); traffic 0 → after 10 s only the cricket, and the same input
    = the same samples (`traffic_zero_falls_silent`); WAV does not dither exact zero
- [x] Other findings outside the table (fixed):
  1. `post.wgsl`: dither changed noise every frame (rolling grain) → static per pixel
  2. `post.wgsl`: glitch bands based on absolute time → based on anomaly identity (flow hash)
     and the glitch fade-out phase; the glitch itself remains purely a reaction
  3. HUD ticker: cursor on the last line blinked constantly → only while typing a new string
  4. HUD anomaly panel: running age "-  12s" ticked every second → fixed time "t+mm:ss"
  5. HUD: demo marking was missing → DEMO label top right (source of type Demo)
  6. drops and shapes lived beyond 10 s (slowest 5 rows/s, drop interval up to several
     seconds) → crossing time ≤ 5,5 s, interval ≤ 1,2 s, slow shapes sped up; everything fades out within ~7 s
  7. privacy 2 used FLICKER for hidden text → static
  8. ICMP type never made it into `Event` (see above)
  9. time-based cricket, WAV dither on silence (see above)
- Reviewed and kept: ARP wave ripple (reaction, 2,6 s), ticker typing (reaction to a string),
  RST flash, noise in the synthesizer (material of hi-hat, cymbal, splash), random selection
  in the reservoir and on step overload (allowed by the spec), F3 performance overlay (measurement).
- [x] `cargo clippy --workspace --all-targets -- -D warnings` clean (also `--no-default-features`),
      152 tests green (+1 ignored live)

## M3c – done (English repo, languages, promo mode, help and legend)

- [x] Repository in English from now on: commits, code comments, CLI help and messages,
      `PROGRESS.md`, new `README.md`, release titles and notes. `SPEC.md` and `SCENES.md`
      translated (content, structure and the truthfulness chapter unchanged). The titles and
      notes of releases m1, m2, m5 and m3a were rewritten in English via `gh`; commit history
      was not rewritten. Releases are now named with an ordinal version (`v0.6.0-m3c`);
      workspace version 0.6.0.
- [x] UI languages: `en` (native), `cs`, `ja`, `de`, `zh-CN`, `es` in `assets/i18n/*.ftl`,
      embedded in the binary (`bitfrost-view/src/i18n.rs`). No UI text is hardcoded: HUD,
      ticker words, tags, class names, F3 overlay, badges, audio state, corner hint, help and
      legend all come from message ids. Probe strings carry markup (`bitfrost-core/src/markup.rs`:
      word keys, IP, MAC, local name, path, domain, URL spans), the viewer translates the
      words at render time, so switching the language re-renders the ticker too.
      `[general] language`, `--lang`, key F2. Katakana in the rain is unaffected by the language.
- [x] Why Fluent and not TOML: plural rules per language (Czech has four forms, Japanese and
      Chinese none), variables and selectors inside the message instead of concatenation in
      code, comments for translators, standard tooling (Pontoon, Weblate).
      Tests: every locale has exactly the ids of `en.ftl`, every message formats without errors
      in every locale, every legend entry has its texts.
- [x] Machine translations (ja, zh-CN, de, es) – marked in `README.md` as to be reviewed.
      Czech written by hand.
- [x] CJK in the glyph atlas: atlas 2048×2048 (32×32 cells of 64 px, u16 glyph indices; the
      rain glyph ring is now u16). Static part (ASCII, Latin with diacritics for cs/de/es,
      symbols, katakana) plus a dynamic LRU cache for CJK: new glyphs are rasterised (SDF,
      ~50 µs each, at most 24 per frame) and uploaded into free cells; snapshots and tests
      rasterise synchronously. Wide characters take two text columns.
- [x] Fonts, both SIL OFL 1.1 (checked, licence texts in `assets/fonts/`): M PLUS 1 Code
      (Latin, kana and Japanese kanji, 6747 glyphs) and Noto Sans SC Regular (Simplified Chinese;
      M PLUS lacks some simplified characters such as 简显络图帮). Noto Sans SC is 8.3 MB,
      embedded, parsed lazily in a background thread when a CJK language is chosen
      (~0.8 s parse); with zh-CN it is preferred for Han characters.
- [x] Promo mode (SPEC 8.1): privacy is now `lab / office / stealth / promo` (key P,
      `--privacy` with names or 0–3, `[privacy] level`). `bitfrost-core/src/promo.rs`:
      HMAC-SHA256 keyed by 32 random bytes from `getrandom`, held only in memory. IPv4
      partial (/16 kept) or full (private stays private, public stays public, loopback /
      multicast / broadcast unchanged), IPv6 analogously (/32, link-local, ULA, global outside
      2001:db8::/32), MAC with OUI kept, local names (generic name + number, suffix kept),
      paths (UNC server → host, directories → generic names, file → category-NN.ext with the
      extension kept), URLs (path always faked), public domains keep/fake (`promo_domains`),
      free text scrubbed (IP/MAC literals, local names). All drawn text goes through one place
      (`bitfrost-view/src/ui.rs`): ticker, anomaly panel, falling words, labels, F3 source names,
      so screenshots and recordings show only fake values. Raw payload in the rain is drawn as
      hex / katakana in promo. A small PROMO badge stays visible even with the HUD hidden.
- [x] Promo test (`crates/bitfrost-view/tests/promo.rs`): replays `tests/pcap/office.pcap`,
      collects the real IPs (flow records and spans), MACs, local names and file names, and
      renders everything the viewer draws (ticker and anomaly panel after every string, F3,
      badges, help, legend, labels, falling words) – first in office mode (most real values
      must be visible, so the test is not vacuous), then in promo with partial/keep (en) and
      full/fake (cs): no real value appears as a token in any rendered text.
- [x] Help and legend: permanent corner hint `? = help   L = legend` (translated, hidden with
      H). `?` / F1: overlay with all keys grouped by purpose (view, privacy, picture effects,
      sound, application). `L`: legend of the active scene; for the rain 37 entries – column,
      drop, three glyph kinds, falling words, white head, all seven shapes, FIN sparks, RST
      flash, ARP wave, glitch, all twelve class colours, labels, ticker, class bars, anomaly
      panel, shown 1:N, DEMO, PROMO. Each entry has a sample drawn by the same renderer:
      shapes and sparks by the scene shaders (extra pipelines into the output target on top of
      the HUD), glyphs from the atlas, colours from the palette. `Scene::legend()` trait
      (`bitfrost-view/src/scene.rs`); test: every shape kind, class, glyph mode, scale mode,
      shape flag, drop flag and rain effect (`RainEffect`) has a legend entry. The legend font
      size shrinks until all entries fit. While an overlay is open the HUD and labels are hidden;
      Esc closes the overlay before quitting.
- [x] Layout toggle moved from L to G (SPEC 9.1); in M3c G only logged (panels came in M3).
- [x] Config: `[general] language`, `[privacy] level / promo_ip / promo_domains`
      (`config/bitfrost.example.toml`), the old `[general] privacy = 1` removed.
- [x] Snapshot options `--legend` and `--help-overlay` (check of the overlays without a window).

### M3c dependencies and licences

- `fluent-bundle` 0.16, `fluent-syntax` 0.12, `unic-langid` 0.9 (MIT OR Apache-2.0),
  `getrandom` 0.4 (MIT OR Apache-2.0).
- Transitive `self_cell` is `Apache-2.0 OR GPL-2.0-only` – used under Apache-2.0 (no GPL).
- Transitive `tinystr` / ICU4X parts are under `Unicode-3.0` (permissive, not GPL) – for review.

## M3 – done (panels, bullet time, info card, trigram cube, waterfall; SCENES 8)

- [x] Panels and layouts (SPEC 3.3, 5.5, 9.1; `bitfrost-view/src/panel.rs`): presets 1, 2, 1+2,
      2x2, 3x3; every panel is a source + a scene + its own camera, rendered into its own HDR
      target (own particles, trails and bloom) and composited into its viewport. Keys: Tab
      (active panel), G (layout), Z (active panel full screen and back), S (source: all, then
      each source), 1–3 (scene of the active panel; 4–9 say "not available yet"), V (trigram
      filter). L and ? refer to the active panel (the legend is its scene's). Panels hidden by
      the layout or by Z pause on their own clock; events they miss are dropped, not replayed.
      Panel title top right: "number · scene · source" plus the scene's status line; with more
      than one panel the active one has a bright frame.
- [x] `[layout]` in the config (`preset`, `panes = [{ source, scene }]`), source = a `[[source]]`
      id, a source name or "all"; a configured source that is not running leaves the panel
      empty with "(not running)". Planned scenes (skyline, tunnel, bytemap, …) fall back to rain
      with a warning, unknown names are an error. Hot reload: the file's mtime is checked once a
      second; a valid change is applied (toast), an invalid one keeps the old layout (toast +
      log). 2x2 example in `config/bitfrost.example.toml` (parsed by a test). CLI: `--layout`,
      `--scene` (first panel), `--scan`.
- [x] Bullet time (SCENES 7.1): Space freezes the simulation of all panels; the active panel's
      camera circles the frozen moment at 0.22 rad/s (2D rain: perspective view of the panel
      plane with a depth spread from the flow identity, ramped in so nothing jumps; 3D scenes:
      extra yaw of the orbit camera). Counters, per-flow statistics, flow records and the ring
      buffer keep running; afterwards the scenes continue from the current state and the camera
      returns (1/e in 0.35 s). Nothing missed is replayed. HUD shows FROZEN.
- [x] Info card (SCENES 7.3, `infocard.rs`, `flows.rs`): a click on any object in any panel picks
      it through a GPU ID buffer (R32Uint, a pick id per (source, flow) assigned in order of
      first appearance; nearest id within 7 px) and shows protocol, peer, name, volume (in/out),
      age and idle time, class, entropy, packets and first-seen time, source. Per-flow statistics
      are kept for every flow regardless of the scenes (120 s after the last packet, cap 65 536).
      RTT says "not measured" (RTT in the probe is M3b). Peer and name hidden in stealth, faked
      in promo (the promo test now renders cards too). Esc or a click on empty space closes it.
      Mouse drag rotates a 3D panel's camera, the wheel zooms.
- [x] Trigram cube (SCENES 2.2, `trigram.rs`): new PayloadSample channel from the classifier
      (`bitfrost-core/src/event.rs`): the first up to 64 B of every 8th payload packet of a flow,
      the first one included (deterministic, per-flow counter), rate limited in the feed (token
      bucket 2000/s, burst 400, on the source clock), counters `payload_packets / samples /
      dropped`. Every triple (a, b, c) is a point in a 256³ cube coloured by the payload class;
      points fade within 8 s; above 200 samples/s the cube draws every N-th (deterministic
      sampler). HUD: live entropy of the recent samples, share of triples in the printable
      sub-cube 0x20–0x7E, total ratio "samples 1:N" (probe × cube), filter. Filters: all / text
      / encrypted / compressed / one flow (the flow of the last info card).
- [x] Waterfall (SCENES 3.1, `waterfall.rs`): 3D spectrogram port × time, 240 rows of 0.25 s
      (one minute), newest row at the back. 15 known services in fixed lanes on the left (ssh,
      dns, dhcp, http, ntp, https, smb, dot, ovpn, ssdp, rdp, ipsec, mdns, https-alt, wg), other
      ports on a log scale (96 bins). Height = bytes (log), colour = class with the most bytes in
      the cell; only cells with traffic are drawn (the time axis itself always flows – the
      allowed exception of SCENES 0.1). Rows are blended with max, not add, so a busy lane does
      not burn to white and a lone packet keeps its brightness. HUD: window, row length, highest
      cell.
- [x] Demo: a persistent beacon (TLS to port 1337 exactly every 5 s, SNI updates.example.net –
      a row of dots in the waterfall) and `--scan` (wide scans: first at 2 s, then every 15 s,
      800 pps for 3.5 s over ~2600 ports – a diagonal ridge). 1337 instead of 8443 because 8443
      is a service lane next to WireGuard, whose ridge hid the dots. The demo synthesises
      payload samples per profile (text, media, binary structures, random).
- [x] Legends: waterfall (7 entries + classes + HUD + panels), trigram cube (11 + HUD + panels);
      new shared entries panel title, active frame, info card, bullet time (also in the rain's
      legend). Tests: every object and effect of each scene has an entry, every payload class
      has a colour entry.
- [x] Texts: ~110 new messages in all six languages (cs by hand; ja, zh-CN, de, es machine
      translated, to be reviewed). New test: every message id written in the viewer's code exists
      in `en.ftl`.
- [x] Truthfulness tests (`crates/bitfrost-view/tests/truth.rs`): silence test for the waterfall
      (65 s simulated, then still) and the cube; determinism of both scenes with the scan on;
      bullet time does not stop the counters; a click opens a card. Synth test: the beacon is
      exactly 5 s apart, the scan reaches > 1000 ports.
- [x] Snapshot: `--scene waterfall|trigram`, `--layout`, `--scan`, `--freeze-at FRAME`,
      `--click FRAME,X,Y` (prints the card).
- [x] Renderer split: `GpuShared` (pipelines, created once), per-panel `Renderer`, window-wide
      `Overlay` (HUD, legend samples, GPU timing).
- Builds without debug info (`CARGO_PROFILE_DEV_DEBUG=0`), `target/` ~4.6 GB, 16 GB free.

## Rename – done (v0.7.1-rename)

- [x] The project is called **Bitfrost** (bit + frost) – previously spelled without the "t".
      GitHub repository renamed to `MrRolid/Bitfrost` (still private; the old URL redirects,
      the documents use the new one), `origin` updated.
- [x] Crates `bitfrost-*`, binary `bitfrost`, window title, HUD and help (`BITFROST`), all
      `.ftl` files, SPEC, SCENES, README, this log, `config/bitfrost.example.toml`, config path
      `~/.config/bitfrost/bitfrost.toml`, release assets `bitfrost-…-linux-x86_64`, the planned
      systemd unit (`packaging/bitfrost-probe.service.example` in SPEC), env var
      `BITFROST_REGEN_FIXTURES`, code comments. The synthetic fixture captures were regenerated
      (their payloads contained the name). `grep -ri` over the tree (outside git history) finds
      the old name only in `LEGACY_NAME` in `crates/bitfrost/src/config.rs`.
- [x] Without `--config`, a config in the old directory is still read when the new one does not
      exist, with one warning asking to move it (test: the new path wins over the old one).
- [x] Titles and notes of the existing releases now say Bitfrost (tags unchanged); a note says
      their binaries still carry the previous name. Version 0.7.1: the requested `v0.6.1-rename`
      would have been older than the already published v0.7.0-m3.
- [x] Fix found on the way: the truthfulness tests crashed llvmpipe now and then (SIGSEGV in the
      driver, 2 of 3 runs) when seven tests created wgpu devices in parallel; they now take a
      shared lock, so only one GPU device exists at a time (4 of 4 runs green, ~3 min).

## Fix-resize – done (v0.7.2-fix)

Bugs from the workstation (GTX 1050 Ti, Vulkan, NVIDIA 580, Linux Mint, X11) on v0.7.0-m3.

**Black screen after resize – cause.** Every frame failed validation with
`In Queue::submit: In a pass parameter: TextureView with '' label is invalid`. A view
is "invalid" in wgpu when its *creation* failed, so the submit references a view that
was never valid. Only two kinds of views had the empty label: the surface frame view and
the panel render targets (HDR scene, trails, bloom chain, all unlabelled). I could **not
reproduce** it here (llvmpipe/lavapipe, Xvfb; fullscreen, edge drag, 333×217, minimise,
layout and scene switches all clean), so the root cause on NVIDIA is not confirmed. Most
likely: after the size change the surface was not (or not yet) reconfigured – winit
delivers `Resized` late or not at all for borderless fullscreen on some X11 setups, and the
old code drew into a `Suboptimal`/stale frame whose view creation fails on NVIDIA; once in
that state nothing ever reconfigured it, hence "every frame, forever". The fix removes all
such paths instead of relying on one guess:
- all size-dependent resources of a panel (scene, trails, bloom mips, every bind group
  sampling them, pick buffer) live in one `PanelTargets`, rebuilt only as a whole;
  no view is held outside it; nothing calls `destroy()`;
- every texture, view and bind group has a label ("panel 2 trail0 1920x1080 view",
  "surface frame view"), so a future error names the culprit;
- before each frame the window's real size is compared with the surface config and
  reconfigured on mismatch; `Outdated`/`Validation` reconfigure, `Suboptimal`
  reconfigures and skips (drawn anyway after 3 in a row, some drivers report it
  permanently), `Lost` recreates the surface; zero size never configures and the
  viewer renders nothing (collapsed panels are skipped too);
- uncaptured errors: debug builds and tests panic; release logs each kind once (then at
  10, 100, 1000 … with the count), rebuilds all targets and the surface once.

**Tests.** `resizes_layouts_and_scenes_without_validation_errors` (truth suite, GPU lock,
skips without a GPU): every step inside `push_error_scope`/`pop_error_scope` – 1280×720 →
1920×1080 → 333×217 → 0×0 (asserts nothing is rendered) → back, layouts 1 / 2 / 1+2 / 2x2 /
3x3, scenes 1–3 in every 2x2 panel, trails and bloom off/on, zoomed resize; a frame after
each step. Unit test for the error counter.

**Startup flash.** The window is created invisible; GPU, glyph atlas and the first frame
are done and presented, then `set_visible(true)`. A `Resized` (entering fullscreen) is
answered with an immediate frame before anything else. Verified on Xvfb (first frame with
`is_visible() == false`); i3 and other tiling WMs map the window on `set_visible(true)` as
usual – not tested on a real i3 here.

**Sound on by default.** `--sound` replaced by `--mute`; `[audio] enabled = true` by default;
the output stream is opened at start (muted = plays silence until M); without a device one
warning "continuing without sound" and the program goes on. Help (M key), new legend entry
"Sound", README, SPEC, example config and all six `.ftl` files updated.

## Fix-vram – done (v0.7.3-fix)

v0.7.2 on the GTX 1050 Ti (4 GB): `Out of Memory`, then `Texture with 'panel 1 trail0
2560x1368' label is invalid`; maximised 2560×1368 black, 2x2 black, the monitor froze after
6–10 F toggles.

**What caused it.** Measured here (lavapipe) with the new registry *and* wgpu's own
allocation counters (`counters` feature): after 300 resizes, 50 fullscreen toggles and 30
layout switches both are byte-for-byte back at the first frame – no Texture, view or bind
group outlives its set. Audit: all size-dependent textures live in `PanelTargets` (plus
the pick buffer inside it); scene caches, the waterfall history and the trigram points are
fixed-size buffers, no map is keyed by size, nothing else holds a view. So there is no
reference leak in our code; what piled memory up on a real GPU:
1. **Hidden panels kept everything.** After 3x3 → 1 the eight hidden panels kept their
   render targets and particle buffers; zoom kept all others at full size.
2. **Old sets were only dropped, never destroyed,** and every `Resized` event of a drag
   allocated a fresh full set (≈ 94 MB at 2560×1368). Their memory came back only through
   wgpu's lazy cleanup after the GPU finished, so with frames in flight several sets were
   alive at once.
3. **The recovery made it worse:** after the first OOM, v0.7.2 rebuilt every target at once
   – at the limit again – and from then on every frame submitted invalid views. The error
   "kind" was always the first line `Validation Error`, so all causes shared one counter
   ("seen 100 times").
4. **Nothing stopped the driver at its real limit,** which on NVIDIA/X11 can take the
   desktop down with it (the frozen monitor).
Not verified on NVIDIA. The F3 overlay now shows the numbers live; if "VRAM targets"
stays flat while "wgpu" or the system's VRAM grows when F is toggled, the rest is in
the driver/swapchain.

**Fixes.**
- Explicit lifetime: every texture/buffer goes through `gpu::create_texture` /
  `create_buffer` (`TrackedTexture`, `TrackedBuffer`); a dropped texture waits in a
  graveyard tagged with the last submitted frame and is `destroy()`ed once
  `on_submitted_work_done` says the GPU finished it – even if something still held a handle.
- Registry `gpu::MEM` (live textures/buffers and bytes, peak); F3: `VRAM targets N MB,
  textures N · buffers N MB · wgpu N MB` (wgpu = internal allocation counter); logged at
  info after each rebuild.
- Panels outside the layout are dropped (scene and source remembered); hidden panels in
  zoom keep only a 1×1 placeholder set.
- Debounce: during a drag the old targets are drawn scaled; rebuilt once the size has been
  stable 150 ms. F is ignored while a fullscreen transition runs (≤ 1.5 s).
- Out of memory: free everything, wait for the GPU, rebuild one step lower – half render
  scale → no bloom → no trails – with one warning in the log and a HUD badge; below the
  last step the panels stop drawing (HUD stays). The same allocation is never retried in a
  loop; OOM never panics, not even in debug builds.
- ~~wgpu `memory_budget_thresholds` at 85 %~~ – removed in v0.7.4, see Fix-budget.
- Input: keys are independent of rendering, the pointer is never grabbed
  (`CursorGrabMode::None`), a lost device leaves fullscreen, hides the window and exits
  with a message; leaving the app always leaves fullscreen.
- Error kinds use the specific "Caused by" line without labels and digits.

**Memory budget** (Rgba16Float, 8 B/px; scene + 2 trails = 24 B/px, bloom chain ≈ 2.7 B/px,
so ≈ 26.7 B per panel pixel; the window's swapchain, ~3 × 4 B/px, comes on top and is the
driver's):

| layout at 2560×1440 | panel size | per panel | all panels | ½ scale | ½, no bloom | ½, no trails |
|---|---|---|---|---|---|---|
| 1x1 | 2560×1440 | 93.7 MiB | 93.7 MiB | 23.4 MiB | 21.1 MiB | 7.0 MiB |
| 2x2 | 1279×719 | 23.4 MiB | 93.5 MiB | 23.4 MiB | 21.1 MiB | 7.0 MiB |
| 3x3 | 852×479 | 10.4 MiB | 93.3 MiB | 23.4 MiB | 21.0 MiB | 7.0 MiB |

Plus ≈ 5 MiB of size-independent buffers per panel (particles, glyph ring, text) and the
glyph atlas. Measured (2x2 at 2560×1440 incl. a 2560×1440 test output): 139 MiB live, peak
228 MiB during resizes (old sets wait for the GPU) – test budget 512 MiB.

**Tests (truth suite, GPU lock, skip without GPU).** `resizes_do_not_leak_gpu_memory`
(300 resizes up to 2560×1440, 50 fullscreen toggles, 30 layout switches with scenes; live
textures and bytes equal to the first frame; validation and OOM error scopes empty),
`grid_2x2_at_1440p_stays_under_512_mb`, `resize_is_debounced`,
`out_of_memory_degrades_instead_of_looping`.

## Fix-budget – done (v0.7.4-fix)

**Why v0.7.3 did not start on the GTX 1050 Ti.** v0.7.3 enabled wgpu's
`memory_budget_thresholds` (resource creation at 85 % of the VK_EXT_memory_budget budget).
wgpu checks the budget of *every* heap an allocation may land in. Heap 2 of that card is
the host-visible device-local BAR window (~100 MB without ReBAR), shared by the whole
desktop (compositor, browser, OBS) and normally over its reported budget
(153.7 MB used of 104.3 MB). wgpu therefore refused a 208-byte allocation inside
`request_device` ("Not enough memory left") and the app exited. Lavapipe has a single heap
far from its budget, so no test could see it.

- wgpu's memory budget thresholds are off for device and resource creation
  (`gpu::instance_desc`). No budget check can prevent start-up.
- Our own guard (`gpu::MemGuard`): heap sizes, flags and budgets are read from Vulkan
  (`vkGetPhysicalDeviceMemoryProperties2` + VK_EXT_memory_budget via the wgpu-hal adapter,
  `ash` 0.38, the same version wgpu-hal uses). It guards the largest DEVICE_LOCAL heap
  only; small host-visible heaps are ignored, and on equal size the heap that is not
  host-visible wins. The limit is 85 % of that heap's start-up budget (its size without the
  extension). When our tracked bytes (`gpu::MEM`) exceed it, the viewer takes the
  out-of-memory degradation path of v0.7.3. Without heap information (other backends) there
  is no guard and only the OOM degradation applies.
- Start-up logs at info which heap is guarded, with size, budget and limit; F3 shows the
  limit as "guard N MB".
- `request_device` failing for a memory reason is retried once with
  `Limits::downlevel_defaults()`, no optional features and `MemoryHints::MemoryUsage`
  (warning in the log); only then the app exits with a clear message.
- Tests: `guard_uses_the_vram_heap_and_allows_startup` (fake heaps of this card: 4 GB
  device-local, system RAM, 100 MB device-local + host-visible at 150 %; start-up allowed,
  heap 0 guarded) and `guard_without_heap_info_or_budget`. Leak and budget tests unchanged.

## M3b-1 – done (v0.8.0-m3b1: RTT in the probe, Planetarium, Collision detector)

**RTT, passive only** (`bitfrost-core/src/rtt.rs`; Bitfrost never sends a packet):
- Per flow a `RttTracker` in the classifier, fed before the L7 decoders. Samples:
  TCP outgoing SYN → SYN-ACK (RTT to the peer), incoming SYN-ACK → ACK (RTT to the client),
  data → covering ACK per direction with Karn's rule (a retransmitted or overlapping segment
  invalidates the pending sample; a retransmitted SYN / SYN-ACK cancels the handshake sample),
  DNS query → response (by id, port 53, not multicast), ICMP / ICMPv6 echo → reply (by
  id + sequence), QUIC: first client long-header packet → first server packet.
- Each flow keeps min, last, smoothed (RFC 6298, α = 1/8) and number of samples. They go
  in the `FlowRecord` channel (`FlowRecord::rtt`): the first sample at once, later ones at
  most once per second per flow.
- Vantage: where one side is local, the leg away from us is the RTT to the peer. On a
  mirror port (local addresses known, neither side local) the two legs of the same flow are
  summed (RTT between the two hosts) and the stats are marked `mirror`; request/response
  pairs seen from a mirror give only one leg and produce no sample.
- Info card: "RTT min 8.0 ms / smoothed 8.2 ms (2 samples)", on a mirror port "... between
  the two hosts (mirror port ...)"; "not measured" only without any sample.
- Demo and fixtures are deterministic by address region (`DemoRegion`): LAN 0.3 ms,
  192.0.2/24 CZ 8 ms, 198.51.100/24 EU 25 ms, 203.0.113.0/25 US 110 ms, 203.0.113.128/25
  Asia 250 ms. The synthetic generator sends a sample at the handshake / first answer,
  then every 5 s of traffic (+0–8 % deterministic spread); the beacon has none (it waits on
  the outer ring). The pcap fixtures answer after the region RTT; `office.pcap` gained ICMP
  pings to the four remote regions (fixtures regenerated).
- Tests: 9 unit tests in `rtt.rs` (both handshakes, retransmitted SYN, data/ACK with Karn,
  no false samples from inbound data or random sequence numbers, mirror legs, request/response
  with duplicates, merge and regions), classifier test `rtt_on_the_host_and_on_a_mirror_port` (20 ms / 23 ms),
  fixture test `office_pcap_rtt_matches_the_known_timing` (min = region RTT exactly,
  smoothed within +20 %, TCP/DNS/QUIC/ICMP samples, all five regions present).

**Planetarium (key 4, SCENES 1.1;** `bitfrost-view/src/planetarium.rs`): the star is this
host (size/brightness = throughput of the last second), planets are remote hosts (size =
bytes of the last minute, colour = dominant class). Orbit radius = minimum RTT on a log
scale with rings at 1 / 10 / 100 ms; a host without a sample waits on a dashed outer ring
labelled "RTT not measured", never at a guessed distance. Motion along the orbit is
proportional to bytes (a turn per 8 MB), moons = connections with a packet in the last 10 s
(at most 12, a fixed step per packet), comets = packets (outward = sent, inward = received,
sampled 1:N within a budget of 240), icy ring = mostly encrypted, new hosts form from a
dust ring (1.5 s), silent ones fade 5 s after a minute without packets. A host probing
≥ 16 ports in 5 s (or flagged as an anomaly) becomes a rogue body that crosses the system
dragging red comets, moving only with its probes. Over 200 hosts every N-th in address
order (shown 1:N). Labels of the busiest planets: address, name, RTT (hidden in stealth,
faked in promo), placed without overlapping.

**Collision detector (key 5, SCENES 2.1;** `bitfrost-view/src/collider.rs`): a new flow is
a collision flash in the centre (size by the first packet); its packets fly out as helix
tracks (first 8 per flow, then every 16th, within a budget of 300; curvature = packet size,
bending side = direction, jet angle = hash of the flow), hits on three tracker layers
(L2/L3), calorimeter towers by the waterfall's port lanes (bytes, decaying τ = 2 s),
muon-chamber hits for an identified L7 protocol, TRIGGER markers for a new SNI, a new file
or an anomaly (4 s). Static detector frame; without packets nothing moves.

**Shared:** new primitive pipeline (`prims.rs`, lines / triangles / lit discs, with GPU
picking) used by both scenes; `CameraHint` per 3D scene (`Scene::camera_hint`); complete
legends (`assert_legend`), all texts in the six languages (de/es/ja/zh-CN machine
translations), `--scene planetarium|collider`, help overlay and README with keys 1–5.

**Overlays never cover each other** (`hud.rs`): the F3 overlay has its own dark box at the
top right (beside the HUD panel, below it when the window is too narrow); the badge line
(DEMO / privacy / shown / sound) and the panel titles are placed below every box they would
touch; the anomaly log moves above the ticker or the F3 box instead of covering them. Test
`overlays_do_not_cover_each_other` (en/ja/de, 2560×1440 … 800×600, layouts 1 / 2x2 / 3x3).

**Tests added:** silence (planetarium 70 s, collider 30 s simulated, then 1 s pixel-identical),
determinism (same input = same pixels, both with `--scan`), click on a planet / track opens
the card, resize + layout + every scene in every panel without validation errors and the
VRAM leak test now cycles all five scenes, promo test that replays `office.pcap` through a
promo viewer in scenes 4 and 5 and finds no real identifier in any drawn string (the same
replay in office mode does show them). The snapshot report now prints the median frame time
and GPU time (`timing:` line).

### Performance, lavapipe (llvmpipe, Xeon E5-2673 v4, 2560×1440, release, demo traffic 2)

Relative comparison only (software rasteriser); median of the second half of 120 frames,
GPU = timestamp queries. "2x2" = the same scene in all four panels (config `[layout]`).

| scene | 1x1 frame | 1x1 GPU | 2x2 frame | 2x2 GPU |
|-------|-----------|---------|-----------|---------|
| rain (reference) | 263 ms (3.8 fps) | 263 ms | 431 ms (2.3 fps) | 434 ms |
| planetarium | 244 ms (4.1 fps) | 246 ms | 343 ms (2.9 fps) | 337 ms |
| collision detector | 218 ms (4.6 fps) | 212 ms | 336 ms (3.0 fps) | 320 ms |
| rain (reference, M3b-2 run) | 263 ms (3.8 fps) | 269 ms | 498 ms (2.0 fps) | 497 ms |
| Yggdrasil | 262 ms (3.8 fps) | 258 ms | 432 ms (2.3 fps) | 438 ms |
| flocks | 222 ms (4.5 fps) | 209 ms | 478 ms (2.1 fps) | 472 ms |

Both new scenes are cheaper than the rain on the same adapter; most of the time is the
per-panel post-processing (bloom, trails), not the scene geometry.

### Not done in M3b-1 / notes for review

- No scene-specific sound (SCENES 1.1 / 2.1 sound sections): audio stays global
  (SCENES 7.8); the new scenes sound like the others.
- No autopilot camera path: `camera_hint` is the home pose; the event-driven camera director
  is SCENES 7.2.
- RTT on a live interface is verified through the classifier with fixtures, not on a real
  network here (no sudo on the build VM, see M1).
- ~~With trails on, a fast rogue body leaves a fading streak of copies of itself~~ – fixed in
  M3b-2 (swept streak).

## Demo-home – done (v0.8.1-demo)

**Home profile** (`bitfrost-probe/src/home.rs`, default of `demo`, `snapshot`, `audio-render
--demo`; `--profile office` keeps the old generator):
- A packet-level generator: real Ethernet frames (TCP with real sequence numbers, TLS
  ClientHello with SNI, QUIC Initial, DNS via the router's forwarder, mDNS, SSDP, DHCP, ARP,
  HTTP JSON polls, MQTT, CoAP/CoIoT, ESPHome API, SMB-like bursts) cut to the capture snaplen
  and fed through the real `Classifier`, like a replay. Names, RTT, L7 verdicts and anomalies
  come from the live code paths.
- 30 devices on 192.168.1.0/24 with US-flavoured fictional host names and matching vendor
  OUIs (phones with private MACs), 32 public peers on documentation ranges with `.example`
  names and fixed RTTs.
- Deterministic timeline of 600 s that loops (table in README): calm passages, swells
  (stream, firmware updates, backup) and two attack episodes. Generated in fixed 100 ms chunks
  of simulated time, so the same seed gives the same packets however the clock advances.
  The phase goes to the HUD through `Feed::stage` ("DEMO · port scan").
- Load: about 660 events/s on average at traffic 2 (office ≈ 2350, so ~28 %); calm ~220/s,
  night ~75/s, backup ~2000/s. `--traffic` scales the load of every phase; device heartbeats
  keep their periods; traffic 0 is silence.

**Detectors** (`bitfrost-core/src/watch.rs`, run in the classifier on every packet):
- Port scan: ≥16 distinct destination ports with a bare SYN from one source within 5 s
  (fixed table, no allocation per packet); alert held 10 s. Marks the probes `ANOMALY` and
  emits an `ANOM` string "port-scan A → B · k ports / 5 s".
- New device: MACs are learned for the first 120 s; afterwards an unknown unicast source MAC
  raises "new-unknown-mac MAC (vendor) · IP" once.
- ARP spoofing, rogue DHCP, DNS tunnelling and LLMNR poisoning exist as disabled hooks: their
  demo phases are left out of the loop until the detectors exist.
- In the home demo the scan is found 0.7 s after the first probe, the new phone with its first
  frame (tests: within 2 s and 1 s). `office.pcap` (it contains a 120-port scan) now also
  shows the detector's alert.
- OUI excerpt (`bitfrost-core/src/oui.rs`): a small table of the vendors in the demo plus
  common ones; locally administered MACs read "private MAC".

**Sound** (`bitfrost-audio`):
- Steady flows (≥40 kB/s for 5 s) hold up to three soft sustained tones on the chord
  (`Msg::Drone`), loudness following the throughput, eased in 1.2 s / out 2 s.
- Discrete notes go through per-kind budgets (new connection 0.5/s, name 0.4/s, FIN, RST,
  broadcast, burst, file); above budget a deterministic every-N-th gate (5 s window) decides.
  The HUD shows "sound 1:N" when N > 1. The synth's voice stealing is deterministic (no RNG).
- The anomaly motif is a tritone figure, clearly apart from the scale notes; it is triggered
  only by detector output.
- Calm phase of the home demo: ~2.6 notes/s (test limit 3/s), night ~2/s; no motif before
  the attack, a sustained tone during the stream.

**Labels**:
- One style for every scene (`labelstyle.rs`): text on a dark semi-transparent rounded
  backing (new rounded-rectangle mode in `text.wgsl`), font size `h/54` clamped to 10–15 px,
  one greedy placer that keeps labels inside the panel, off each other and off the HUD boxes
  of the last frame; leader lines when a label had to move away.
- Planetarium: the busiest N planets (N = panel height / 54 px, 3–20) plus up to 6
  selected, anomalous or new ones; each shows name, address (privacy level) and RTT. Name:
  SNI of a flow to it, else the host directory (`hosts.rs`: names announced over mDNS / DHCP
  bound to the device's MAC and address, DNS answers, LAN vendor by OUI). The planet discs of
  labelled bodies are kept free; the least active labels drop out first.
- Snapshot / test hook `Viewer::label_report` lists every label that covers another label or
  a HUD box.

**Tests**: home packets deterministic per seed and scaled by `--traffic`; timeline order and
loop; one loop through the classifier – phases in order on the HUD stage, scan and new device
detected in time, no alert outside the attacks; calm notes/s, motif and sustained tone in the
audio render; same seed → same pixels (planetarium, home); labels never cover each other or
the HUD in all five scenes at 960×540 and 480×270; placer unit test; host directory; demo
phase keys in all six languages.

### Not done in Demo-home / notes for review

- ~~The office profile still produces its anomalies directly~~ – fixed in M3b-2: it builds
  the attack frames and the detectors raise the anomalies.
- Detection on live traffic is untested here (no capture on the build VM); the new-device detector
  will report every device that first talks after the 120 s learning window – a phone waking
  up counts as "new" on a fresh start.
- ~~The waterfall's lane names are hidden where the ticker covers the front edge~~ – M3b-2:
  they move to the back edge or out with a leader line; hidden only without any free space.
- Sound tuning was done by counting notes in rendered WAVs, not by listening.
- In the rain, labels keep their old content (stacked IPv4 octets); only the style changed.

## M3b-2 – done (v0.9.0-m3b2: Yggdrasil, Flocks, honest office anomalies)

**DNS side channel** (`bitfrost-core`): the classifier emits a structured `DnsSample` for every
DNS, mDNS and LLMNR message it parses (question, type, response code, answer count and up to 8
answers with TTL, CNAME target and address); it goes to the viewer through its own SPSC ring
(4096, drops counted as `dns_dropped`). The ticker strings stay as they were (rate limited);
the tree needs every message with its TTL.

**Yggdrasil** (key 6, `yggdrasil.rs`, SCENES 3.3):
- The tree grows only from questions: root (the resolver) → TLD → domain → subdomain, one
  node per label, max depth 7 (deeper names end in a leaf); reverse lookups collapse to
  `in-addr.arpa`/`ip6.arpa` with the address as one leaf. Layout by name hash (cylinder:
  radius and height by depth, angle inside the parent's sector), no randomness.
- Branch thickness = questions in the last 5 minutes for the subtree (30 × 10 s buckets),
  eased; a branch with no question for 5 minutes and no leaf disappears.
- Leaves: answered (green, size by answer count), pending (white outline, up to 5 s), NXDOMAIN
  (red X), empty answer / NODATA (hollow grey), SERVFAIL/REFUSED (orange), unanswered after 5 s
  (dim). Negative leaves stay 60 s (the negative TTL from the SOA is not decoded).
- TTL: the leaf turns yellow in the last 20 % (max 30 s) of its TTL, then falls 2.5 s and is
  gone. CNAME chains are dashed cyan grafts from the alias to the target's branch. mDNS
  announcements without a question grow nothing; they only refresh names already asked.
- A question sends a pulse up the branch (budget 120/s, every N-th above it, HUD "pulses 1:N");
  leaves above 2500 are sampled every N-th by name ("leaves 1:N").
- Labels: resolver, TLDs, the busiest domains and the selected, negative or new names; stealth
  hides names, promo fakes them (SPEC 8; a one-word internal TLD is faked too).

**Flocks** (key 7, `flocks.rs`, SCENES 3.6):
- One bird per active flow (source, flow id); flocks = the visual class (catalog rule), each
  with a fixed nest on a ring around the LAN centre.
- A new flow takes off from its source side – the LAN centre when a local host opened it, the
  outer rim towards the remote side otherwise – and flies a fixed curve to its place at the
  nest in 2.5 s. Then fixed-step (1/30 s) boids: circling the nest on the flow's own ring
  with a speed from its packets/s (0 pps = hovering, still), cohesion, alignment, grid
  separation. No random term; everything is a function of flow data and hashes.
- FIN/RST or 15 s without a packet: the bird lands at the nest within 2 s and disappears.
- Anomalies (detector output) are predators keyed by the attacker's address: a red bird that
  flies towards the nearest flock; birds inside its fear radius veer away. It stays 10 s after
  the last anomalous packet, then fades.
- Birds above 2000 are sampled every N-th by flow (HUD "birds 1:N"); labels show the LAN,
  nests with counts, predators and the busiest birds (name, address, pps).

**Both scenes**: complete legends (checked by `assert_legend`), texts in all six languages,
info card on click (GPU picking ids), `camera_hint`, all panels and layouts, the unified label
style with the placer; home demo tuned (the home generator now has DNS TTLs 30 s – 1 h, CNAME
chains to a CDN for a quarter of the services, `home.arpa` names and PTR lookups from Home
Assistant and the NAS, an empty AAAA answer for the printer, WPAD and Chrome's random probes
as NXDOMAIN, address-bar typos, occasional SERVFAIL from the firmware server).

**Demo timeline**: evening 16 s, the port scan from the camera from 16 s with the first probe
at 20 s, the rest shifted, the loop stays 600 s. Fixed a pre-existing bug on the way: the guest
phone could browse before its DHCP join (new device seen 1 s early).

**Office profile truthfulness**: it no longer sets `ANOMALY` or writes alert strings itself.
The scan profile is real inbound SYN frames from 10.13.37.66 and the unknown device a real ARP
frame; both go through the same `Watch` detectors (learning window 15 s for the office). New
test for both profiles: every flagged event is one the detectors marked, every alert string
comes from a detector (`port-scan` / `new-unknown-mac`).

**Waterfall**: a lane name that collides with the ticker or another HUD box moves to the back
edge of its lane, then out with a leader line; hidden only when there is no free place.

**Planetarium scanner fix**: in the home demo the scan runs between two LAN hosts, where the
initiator is the flow's "local" side, so the rogue body was the victim (the NAS). Detector-marked
packets of a LAN-to-LAN flow now go to the initiator's planet (the camera), and the bare-SYN
port count only counts probes the peer sent.

**Swept streaks**: with trails on a fast object is drawn as a streak from its previous-frame
position, so the trails show one continuous line, not copies: the planetarium's rogue body,
comet tails (they cover at least one frame step), Yggdrasil pulses, flocks birds, and the
rain's sparks (capsule quad along the velocity × dt; dt is 0 in bullet time, so a frozen spark
is a dot). Checked: collider tracks are continuous lines already, waterfall rows and trigram
points do not move.

**Tests**: unit tests for both scenes (tree only from questions, NX/empty, TTL fall, CNAME
graft, mDNS without a question; one bird per flow, landing, hover, predator, determinism);
silence (still picture), determinism, home determinism and card on click for both; label
non-overlap at 960×540 and 480×270 for all seven scenes; promo hides real values in scenes
4–7; validation, resize and VRAM-leak cycling through all seven scenes; the overlay test with
the scene 6/7 status lines; timeline test (first probe at 20 s); "every anomaly comes from a
detector" for office and home. Test fixes: the home audio test rendered only up to the end of
the port scan and now renders through every phase it checks (the calm phase comes after the
scan now); `no_alloc` counted allocations of every thread and failed about one run in three
(4 allocations from the test harness) – it now counts only on the thread playing the audio
callback.

Totals: clippy clean (all targets); 255 tests pass, 1 ignored (as before).

**Performance** (lavapipe, see the table under M3b-1): Yggdrasil 262 ms / 2x2 432 ms, flocks
222 ms / 2x2 478 ms, rain reference in the same run 263 ms / 498 ms (load 26–28 on the
machine). After 120 s of the home demo (grown tree, ~70 k events): Yggdrasil 246 ms, flocks
244 ms at 1x1.

### Not done in M3b-2 / notes for review

- Negative caching TTL (SOA minimum in the authority section) is not decoded; negative leaves
  hold a fixed 60 s.
- DNS over HTTPS / TLS / QUIC is invisible to the tree (encrypted); only plain DNS, mDNS and
  LLMNR grow it.
- Flocks: the flock of a flow is its visual class at the flow's first event; a flow whose
  class changes later (e.g. TLS → anomaly) keeps its bird in the original flock and the
  predator is a separate bird.
- Visual tuning was done on snapshots (llvmpipe), not on a real monitor.

## Watcher-1 + release prep – done (v0.10.0-rc1)

### Part A – the Watcher (SPEC 2.7)

- [x] `bitfrost_core::watch` rewritten: 10 active detectors (port-scan, new-device, arp-spoof,
      rogue-dhcp, rogue-ra, llmnr-poison, mac-flood, syn-flood, rst-storm, foreign-dns;
      dns-tunnel reserved). Every rule is documented in the module and in SPEC 2.7; thresholds
      and what the network is known to look like live in `[watch]` (example in
      `config/bitfrost.example.toml`, parsed and validated in `crates/bitfrost/src/config.rs`,
      passed to live capture and replay). Passive only: nothing is sent, nothing blocked.
- [x] Fixed memory: all tables are fixed rings or arrays sized at start. `tests/watch_alloc.rs`
      counts allocations with a global allocator: 0 allocations and 0 notes over 220 000
      benign packets in the steady state. All time arithmetic saturates (the pcap fuzz test
      found an overflow; `fixtures.proptest-regressions` keeps that seed).
- [x] Negative cases with tests: boot gratuitous ARP, DHCP renumbering after `arp_quiet_seconds`,
      VRRP / HSRP / CARP virtual MACs, solicited answers, DHCP renew from the known server,
      normal mDNS announcements, the sleep proxy, a device with hard-coded 8.8.8.8 learned
      while learning, the SYNs of a port scan not counted as a SYN flood. 24 unit tests in
      `watch/tests.rs` (positive and negative per detector, note round trip, aggregation,
      disabled detectors); each emitted id is checked against the lists the i18n test uses.
- [x] Evidence (A2): a note is the summary markup plus a machine-readable trailer (markup span
      `x`, never displayed): version, severity, new/update, incident id, occurrences, packets,
      first/last ns, detector, rule id, and fields (IPs, MACs with OUI vendor, names, rates).
      Incidents are keyed (detector, key) in a table of 64; updates at most every 2 s.
- [x] Viewer (A2/A3): the anomaly box shows one line per incident with severity mark
      (○ info, ● warning, ▲ alert) and ×N; a click on a line (or the box: the newest) opens
      the anomaly info card (detector, severity, rule in plain words, first/last, packets,
      evidence; wrapped values; stealth bars, promo fakes). Info = box only; warning = plus
      earcon and the scenes' marks; alert = plus glitch of every panel and the box enlarged
      for 8 s. The rain glitch fires only for alerts; marked packets only flash.
- [x] `bitfrost watch` (A4): live capture options of `run`, or `--replay FILE` (full speed), or
      `--demo [--profile]`; text or `--json` (one object per line: anomaly, update, summary);
      per-detector summary every `--summary-every` s (600) and on exit / Ctrl-C / end of the
      replay. Times are UTC for captures, `t+` for the synthetic demo.
- [x] Demo episodes (A5), packets only: home – ARP spoofing 150–180 s (the Windows laptop
      tells the NAS and Home Assistant "192.168.1.1 is at my MAC"), rogue DHCP 380–410 s
      (a guest's GL.iNet travel router offers its own gateway/DNS), LLMNR poisoning
      480–510 s (the camera answers "nass" and "wpad"); office – ARP spoof at 33 s, rogue DHCP
      at 47 s, LLMNR poisoning at 61 s. Full-loop tests: one home loop produces exactly six
      new notes at the expected times and severities – port scan (warning), ARP spoofing of
      the gateway (alert), the new phone (warning), the travel router as a new device
      (warning) and its rogue DHCP offers (alert), LLMNR poisoning (alert); every anomaly the
      office profile shows comes from a detector, and 150 s of it produce exactly
      {port-scan, new-device, arp-spoof, rogue-dhcp, llmnr-poison}.
- [x] i18n: 100 new messages and 4 changed (legend glitch / anomaly panel, class description,
      help click) in all six files; `REVIEW.md` lists them; a test checks that every detector,
      severity, rule, field and word id has an English message.
- [x] README section "What the Watcher detects and what it does not" (A7).

### Part B – release prep

- [x] Licence GPL-3.0-only for the whole workspace (`LICENSE`, `license`/`authors` in every
      Cargo.toml, `publish = false`). `deny.toml`: licences (allow-list of GPL-compatible
      licences), advisories, bans, sources – `cargo deny check` passes; one documented ignore:
      RUSTSEC-2026-0192 (ttf-parser unmaintained, via fontdue and winit, no upgrade exists).
      Duplicate versions are warnings only (foldhash, linux-raw-sys, miniz_oxide, rustc-hash,
      rustix, syn, thiserror ×2; hashbrown, windows-sys ×3). pin-project-lite 0.2.18 (yanked)
      → 0.2.19.
- [x] `THIRD_PARTY_LICENSES` via cargo-about (`about.toml`, `about.hbs`,
      `packaging/third-party-licenses.sh`): 213 crates, the fonts (M PLUS 1 Code 1.100 and
      Noto Sans SC 2.004, OFL-1.1, unmodified), the OUI excerpt and JA4. OUI source: the IEEE
      MA-L public listing; IEEE publishes no licence for it; the excerpt is 30 factual
      prefix→vendor entries with our own short names (Wireshark, systemd hwdb and Debian
      ieee-data redistribute the full list). SPEC 0 now says: JA4 (BSD-3-Clause) is fine, the
      other JA4+ fingerprints (FoxIO License 1.1) must not be implemented.
- [x] Version 0.10.0; window title and `--version` say "0.10.0 beta".
- [x] Docs: README rewritten (install per package, glibc 2.31, permissions, AppImage limits,
      Watcher, legal note, translation status, screenshots and a GIF from the home demo in
      promo mode rendered with `snapshot`, new `--sequence FROM,EVERY`), CHANGELOG.md,
      SECURITY.md, CONTRIBUTING.md (clean-room rule).

### Hygiene audit (B2)

gitleaks 8.30.1 over the full history and the working tree: **no leaks**. No e-mail
addresses in file contents, no tokens, no private paths. Public IPs only 8.8.8.8, 1.1.1.1,
9.9.9.9 and GitHub's. The pcaps in `tests/pcap/` are synthetic (a test asserts they match the
generator byte for byte; documentation ranges, locally administered MACs); no PNG or real
capture was ever committed.

Fixed in the tree: Czech demo and test data translated (`*.firma.local` → `*.corp.local`,
`firma.test` → `corp.test`, device names, `/api/nahrat`, Czech news sites → `.example`, the
OpenVPN label "hard reset klient" → "client", the Czech scale aliases in `music.rs` removed),
the build host's name and a user name removed from synth data and from this file, Czech
quotes in this file. Czech remains only in `cs.ftl`, the glyph list in `font.rs` and the
Czech translation test in `ui.rs` (on purpose). The three fixture pcaps were regenerated.

History only (report, not rewritten; the public step will squash): Czech commit messages in
473447e, 130941f and 1beb0b4; about 1 030 Czech lines in files before 9072499; the build
host's name and the local user name in old blobs; the old project name in old paths.
Untracked `m0-snapshot.png` / `m1-replay-snapshot.png` show the old name and a Czech label –
never publish them.

### Packaging (B3)

- `.github/workflows/ci.yml` (every push): fmt, clippy `-D warnings`, tests with lavapipe
  (`WGPU_BACKEND=vulkan`; fails if a GPU test reports "skipped"), cargo-deny.
- `.github/workflows/release.yml` (tag `v*` or manual with a tag): Linux built in an
  `ubuntu:20.04` container (the job fails if a symbol newer than GLIBC_2.31 appears) →
  `bitfrost-<v>-linux-x86_64`, `bitfrost_<v>_amd64.deb` (cargo-deb), `bitfrost-<v>.x86_64.rpm`
  (cargo-generate-rpm), `Bitfrost-<v>-x86_64.AppImage`; Windows on `windows-latest` →
  `bitfrost-<v>-windows-x86_64.zip`; then a GitHub pre-release "Bitfrost <v>". No .sha256.
- deb/rpm: `/usr/bin/bitfrost`, desktop file, icon (own SVG + 256 px PNG), man page
  `bitfrost(1)`, post-install `setcap cap_net_raw,cap_net_admin+ep` with a clear message on
  failure. Package version `0.10.0~rc1` so it sorts before 0.10.0. Verified locally with
  cargo-deb 3.8.0 and cargo-generate-rpm 0.21.1; the AppImage only in CI.
- AppImage cannot keep capabilities (mounted `nosuid`): demo and replay only, documented.

### Windows decision

Included. The cfg-gating already existed; one change was needed (`running_as_root` is
Linux-only). `cargo check` passes with and without sound (cpal/WASAPI); a mingw build ran
under wine (`--version`, `gen-pcap`, `bench`, a clean "live capture is Linux-only" error, 159
core/probe/audio tests). Not tested: the window and GPU on real Windows. No default config
path on Windows yet (only `--config`; an `%APPDATA%` fallback is a follow-up).

### Not done / notes for review

- The detectors are checked on synthetic packets only; no live network here.
- `arp-spoof` sees other hosts' poisoning only on a mirror port or the gateway; on a switched
  port it sees broadcasts and what targets this host (documented in the README).
- DNS tunnelling, Wi-Fi deauth and the disk ransomware pattern stay for later.
- CI: the first run (on c0f6c08, the commit tagged v0.10.0-rc1) failed only on a new clippy
  1.100 lint (`needless_range_loop` in `bitfrost-audio/src/synth.rs`); fixed in the next
  commit, after which CI passes (fmt, clippy, tests on lavapipe ~16 min, Windows check,
  cargo-deny). The release assets are not affected (code unchanged in behaviour).
- Release run: Linux build needs glibc 2.30 at most (checked limit 2.31); all five assets
  built and published as the private pre-release "Bitfrost 0.10.0-rc1".
- Cosmetic: scene address labels are drawn over the info card's left edge (visible in
  `docs/img/rain-alert.png`). Fixed in rc2.

## rc2 – fixes before the public release – done (v0.10.0-rc2)

Reported from a live home network on rc1: a Raspberry Pi that announces itself over mDNS but
was silent during the first 2 minutes was reported as a new device later; the Flocks predator
for it was labelled with a different LAN address; labels over the card.

### 1. Known devices across runs

- [x] The Watcher's MAC table records per device first / last seen, whether it was seen in
      this capture and the source (interface) it was last seen on; `Watch::seen_devices()`
      exports them with the vendor and the names the device owns (DHCP host name, mDNS,
      NetBIOS – from the existing name-owner table). `WatchConfig::remembered` (MACs from
      earlier runs) is part of the baseline like `known_macs`.
- [x] `bitfrost_core::watch::known`: the state file format (tab-separated text, a comment
      header, MAC, first / last seen in Unix seconds, vendor, up to 4 names; damaged lines are
      skipped, fields cleaned so a name cannot break the line format; at most 2048 devices per
      file, the oldest are forgotten).
- [x] `bitfrost_probe::known`: one file per interface, `$XDG_STATE_HOME/bitfrost/` or
      `~/.local/state/bitfrost/devices-<iface>.tsv`, directory created 0700, atomic write
      (temporary file + rename). The live capture thread loads the files of the captured
      interfaces on start and writes the changed ones every 60 s and when capture stops; each
      device goes to the file of the interface it was last seen on. Demo and replay never get a
      state directory.
- [x] `[watch] remember_devices = true` (default; `false` keeps no state). `learn_seconds` and
      `known_macs` unchanged.
- [x] Tests: `known_device_silent_then_talking_and_remembered_across_runs` (seen while
      learning, silent 10 minutes, talks again: nothing; its record round-trips through the
      file format; a second run with the state where it is silent during the whole learning
      window and talks 10 minutes later: nothing; the same second run without the state reports
      it; a never-seen device is still new), file format tests, a per-interface file round trip
      with the private directory mode.

### 2. Anomaly highlights follow the culprit

Cause: Flocks made the predator "the side that opened the marked flow". When this host opens a
connection to a new device (its web interface), the device's answer is the marked frame, but
the initiator is this host – the predator showed this host's address. For ARP events without a
flow record it even took the address from the flow id bytes.

- [x] Every detector marks only packets its culprit sent, so the culprit is the marked
      packet's sender: `watch::sender(event, record)` (direction + record; ARP: the sender
      address). `NoteView::culprit()` reads the culprit from the evidence: scanner, new device,
      claiming MAC (ARP poisoner; with the claimed address only for matching), rogue DHCP
      server, rogue router, poisoning responder, foreign-DNS device; none for floods.
- [x] Flocks: the viewer passes anomaly notes to the scene before the marked packets (a note
      leaves the probe before its packet); a predator is keyed by its culprit – address, or MAC
      for an ARP poisoner – and labelled with address and MAC (+ vendor).
- [x] Planetarium: a marked outbound packet is turned around so the rogue body is the sender
      (before: only between two private addresses when this side opened the flow).
- [x] Rain (flash, glitch, note text in the column) and the collision detector (trigger) mark
      the marked packet's own flow and show the note text – correct by construction; the test
      checks that the note's flow is the marked packet's flow and that its sender is a culprit.
- [x] `tests/anomaly_source.rs`: real packets through classifier and Watcher – a new device
      answering a connection this host opened, a LAN port scan, ARP spoofing of the gateway, a
      rogue DHCP server – then Flocks and Planetarium (new GPU-less `Planetarium::model`): every
      predator / rogue body is a culprit, every culprit has its predator, this host is never
      blamed, the poisoner is labelled by MAC; plus the culprit fields per detector.

### 3. Cards above labels

- [x] The info card (and the anomaly card – the same box) is now a HUD box ("card"), so the
      label placer keeps every scene label out of it; a label that only fits under it is left
      out. The card is still drawn last.
- [x] `SnapshotReport` carries the label and HUD boxes; new GPU test
      `cards_stay_above_every_label` (rain, planetarium, flocks; home profile, a click opens a
      card): the card is a HUD box and no label overlaps it.
- [x] `docs/img/rain-alert.png` re-rendered (same scene: home demo, promo, ARP spoofing card;
      `snapshot --demo --profile home --privacy promo --scene rain --size 1600x900 --fps 6
      --frames 1000 --click 990,1520,836`).

### 4. Hygiene

- [x] Deleted the untracked `m0-snapshot.png` and `m1-replay-snapshot.png` (ignored, never
      committed); no other untracked files. `.gitignore` also covers GIF / APNG / WebP / video
      renders and the known-devices state files.

### 5. Catalog

- [x] SCENES 4.3 is now "Topology map" (extends the holographic table), marked as the next
      scene after the public release: persistent hosts (idle ones dim with "last seen"),
      LAN by subnet around the gateway, switches only from LLDP / CDP / STP, names from mDNS /
      DHCP / OUI; Internet grouped by a cycling key (ASN from an offline table with a
      GPL-compatible licence – DB-IP Lite ASN, CC BY 4.0, terms to be checked; owner by DNS /
      SNI suffix; TLD); edges are real flows; no data source = "unknown" group. Data table and
      recommended order updated.

### 6. CI finding: promo collision

- [x] The first CI run of rc2 failed in `promo_full_fake_domains_hides_every_real_identifier`
      (passed locally): with the random per-run key a real 192.168.1.x address was faked to
      another 192.168.1.x address that is itself real in the fixture (the fake kept the /24
      with probability 1/256 per address). `Promo::ipv4` now never returns an address in the
      real /24 (partial and full mode); unit test over 64 keys and three subnets.

### Notes for review (rc2)

- CI: green on a92ec6c (fmt, clippy, tests on lavapipe, Windows check, cargo-deny) after the
  promo fix above. Release run on tag v0.10.0-rc2: all five assets (Linux binary, .deb, .rpm,
  AppImage, Windows zip) built and published as the private pre-release "Bitfrost
  0.10.0-rc2".

- The state file is written by the capture thread; it was tested through unit tests and the
  file round trip, not on a live interface here (no capabilities, and `run` refuses root, so
  the user-namespace trick does not work for the binary).
- A new device's evidence address is whatever its frame claimed; an ARP poisoner that is also
  new to the network is therefore a "new device" with the claimed (gateway) address, while its
  ARP-spoof predator is labelled by its MAC.
- The first run on a network still learns only for `learn_seconds`; a device that sleeps
  through that first window is reported once, then remembered.

## rc3 – Windows startup, device names, return notices – done (v0.10.0-rc3)

Reported on rc2: the Windows zip did not start on a GPU-less Windows VM nor on a Panasonic
Toughpad FZ-G1 (integrated Intel graphics) – a window flashed and the program was gone.

### 1. Windows startup

- [x] Cause, reproduced in CI with the rc2 zip on `windows-latest`: `bitfrost.exe` was a
      console program; started without arguments (a double click) clap printed the usage into
      a console that closed at once ("exited with code 2"). `rc2 demo` itself ran on WARP.
      A second suspect for the Toughpad (old Intel GL / DX11-class driver that cannot satisfy
      the default limits) is covered by the fallback chain and reduced mode below.
- [x] `bitfrost.exe` is now a GUI-subsystem build that starts the demo without arguments;
      `bitfrost-console.exe` (same code, `include!("entry.rs")`) is the console build for
      terminals and attaches to the parent console. Both in the zip.
- [x] `fatal.rs`: panic hook (main-thread panics stored for the report), top-level error
      handling, `explain()` maps the failure (no adapter, features / limits, surface, assets,
      window) to cause and remedy; on Windows a MessageBoxW with the log path
      (`BITFROST_NO_DIALOG` suppresses it for CI). The log is a tee (stderr + file):
      `%LOCALAPPDATA%\Bitfrost\bitfrost.log` / `~/.local/state/bitfrost/bitfrost.log`, the
      previous run kept as `bitfrost.old.log`. Sound: `Audio::new` behind `catch_unwind`,
      continues muted with a warning.
- [x] `adapter.rs`: ranked candidates – Windows DX12, Vulkan, GL, DX12 WARP; Linux Vulkan, GL,
      lavapipe (CPU) – each assessed (compute, vertex storage, storage buffers ≥ 4, bind groups
      ≥ 3, workgroup ≥ 64 are needed; below the default limits or a software renderer in a
      window = reduced), every attempt and rejection logged; `force_fallback_adapter` last.
      The error lists every attempt.
- [x] Reduced mode: quality starts at the lowest level (half scale, no bloom, no trails),
      drops / sparks / shapes thinned by 2; HUD "reduced mode: <reason>" (`hud-reduced`).
      GPU test `reduced_mode_starts_low_and_says_why`.
- [x] Assets: fonts, translations, shaders and the example config are embedded
      (`include_str!`/`include_bytes!`); `diag` compiles every shader inside an error scope.
      Config: `%APPDATA%\bitfrost\bitfrost.toml` on Windows, `bitfrost.toml` next to the exe
      as the last fallback; nothing relative to the working directory.
- [x] `bitfrost diag`: version, OS, log, config, each adapter (backend, type, driver, verdict,
      shader model, limits, features), the choice and why, opening the device, sound devices,
      asset checks; exits non-zero on a problem.
- [x] CI `windows-smoke` (windows-latest, no GPU → WARP): release build; rc2 reproduction
      (informational); `bitfrost-console diag`; two demo snapshots to PNG; the GUI exe started
      without arguments must still run after 30 s with an adapter and no "fatal:" in the log;
      artifacts uploaded. Run 47505089178 green: diag chose "Microsoft Basic Render Driver
      (Dx12, Cpu)" in reduced mode, the window ran.
- [x] README "Windows" section, `packaging/windows/README.txt` rewritten, release zip and notes
      include `bitfrost-console.exe`.

### 2. Device names

- [x] `bitfrost_core::devnames`: one process-wide table MAC → (name, origin Config / User);
      names cleaned (no control characters, commas, tabs; ≤ 40 characters); a generation counter
      tells live capture when to save.
- [x] `[devices]` in the config (`"aa:bb:cc:dd:ee:ff" = "name"`, invalid MAC = error), applied
      on every config load (all commands).
- [x] Info card: line "device" (name and vendor) for a flow's private far side with a MAC; N
      opens a name field (current name to edit), Enter saves, Esc cancels, empty = remove; hint
      line in the card, toast "saved" / "for this session" / "removed" / "LAN devices only".
      Live capture writes user names as the 6th column of the known-devices file (every 60 s
      when changed and at stop) and loads them on start.
- [x] Shown in rain labels, Planetarium names, Flocks labels and predators, the info card, the
      anomaly box and event log (Watcher summaries and `mac_vendor` evidence carry the name as a
      local-name span) and `bitfrost watch`. Promo fakes, stealth hides (tests in `ui.rs`,
      `infocard.rs`).

### 3. Return detector

- [x] `Detector::Return` ("device returned"), new `Severity::Notice` (letter `o`, between info
      and warning). A known MAC whose previous packet is older than `absent_after` (or, never
      seen in this capture but remembered / in `known_macs`, the capture start) raises
      "<user name | announced name | vendor | MAC> is back after 2 h 14 min" with MAC, IP, name
      and time away; keyed per MAC.
- [x] `[watch.return]`: `enabled` (false), `absent_after` ("2h", "90m", "1h30m", "45s" or
      seconds), `watch` (MACs or names; empty = all known devices).
- [x] Presentation: orange ◆ in the anomaly box, the event log (the ticker now takes notices)
      and the legend (`legend-rain-notice-*`, covered element `Common::Notice`); a soft
      in-scale chime (`Sound::Chime`: three bell tones rising, sine + inharmonic partial) for a
      new notice, never the earcon, no glitch. `bitfrost watch` prints `NOTE`.
- [x] Tests: absent 2 h 5 min raises it once, 1 h 50 min nothing; off by default and the watch
      list; replay of a pcap with a 2 h 5 min gap (paced to seconds) raises it on capture
      time; the home demo (household phone "Kims-iPhone", seen in the evening, back 8 s into
      the night, demo `absent_after` 5 min) – the phase test now expects 7 events per loop.
- [x] README note: tracking arrivals is monitoring of persons (GDPR, workplace rules) – off
      by default for that reason; same in the example config and SPEC 2.7.

### 4. Texts and docs

- [x] Legend, help (N), all six .ftl files (17 new ids, the anomaly-panel legend changed),
      `assets/i18n/REVIEW.md`, CHANGELOG, SPEC 2.7, README, example config.

### Notes for review (rc3)

- CI: green on 17e7034 (fmt, clippy, tests on lavapipe, Windows check, Windows smoke test on
  WARP, cargo-deny). Release run on tag v0.10.0-rc3: all five assets (Linux binary, .deb, .rpm,
  AppImage, Windows zip with `bitfrost.exe` and `bitfrost-console.exe`) built and published as
  the private pre-release "Bitfrost 0.10.0-rc3".
- Not tested on the two affected machines (no access); the CI runner without a GPU is the
  stand-in. Please try the zip on the VM and the Toughpad; if it still fails, the message box
  and `%LOCALAPPDATA%\Bitfrost\bitfrost.log` (or `bitfrost-console.exe diag`) say why.
- N is only offered for a flow whose far side is a private address with a MAC (a LAN device);
  this host's own MAC is not nameable from a card.
- The chime was checked by rendering, not by listening (no sound on the build VM).
- Live capture saving names was tested through the file round trip, not on a live interface.

## rc4 – corrections, topology map, clearer trigram cube – done (v0.10.0-rc4)

### 1. Return notices on by default

- [x] `[watch.return] enabled = true` in the code defaults and the example config (a known MAC
      reappearing after an absence is security relevant); the GDPR / workplace note removed
      from README, SPEC 2.7 and the legend (`legend-rain-notice-body`,
      `watch-rule-device-returned`); the general legal note stays. Tests flipped
      (`return_is_on_by_default_and_follows_the_watch_list`, config default).

### 2. Office demo: back from lunch

- [x] `dana-laptop` (00:14:22:5b:3c:19, 192.168.1.58) is learned at the start (ARP + DHCP with
      its host name), leaves, returns at 140 s and every 300 s after (staged DHCP renewal and
      ARPs through the real Watcher; demo `absent_after` 2 min = a two-hour lunch). Test
      `office_laptop_back_from_lunch`; the office detector list includes Return; README
      office episode table. The home phone episode (518 s) stays.
- [x] Office flow records now carry MACs like the classifier's (this workstation, the gateway
      for the resolver and every Internet peer, a per-address MAC for LAN peers; the staged
      scanner's packets have no Ethernet header) – the topology map finds the gateway in it.

### 3. Randomized MACs

- [x] `oui::randomized` (locally administered, unicast, non-zero): "randomized MAC" in the info
      card (device line), rain / flocks / planetarium labels, anomaly evidence (`mac_vendor`),
      Return summaries and `bitfrost watch` (word `w-randomized-mac`).
- [x] "possibly <name>": `devnames` keeps the names each MAC announced (DHCP, mDNS, NetBIOS;
      also from the known-devices file); a randomized MAC without a name of its own whose
      announced name matches one announced by a named device gets the hint – never merged.
      README and legend explain that names, the known-device memory and return notices follow
      the MAC. Tests in `devnames`, `oui`, `infocard`, `ui`, `watch`.
- [x] `devnames::same_name` no longer allocates (the Watcher calls it per announcement; caught by
      the `watch_alloc` steady-state test).

### 4. Topology map (scene 8, `topology.rs`)

- [x] Persistent nodes (by address, or by MAC for a device without one – merged into its
      address node once it shows one); idle after 30 s: dimmed, label "last seen <time> ago".
- [x] LAN: subnets (/24, /64); the gateway = the MAC with the most Internet-bound flows, hub
      of its subnet (arcs on the LAN half, address order); other subnets as rings in a column;
      "no address yet" ring for MAC-only devices; switches only from LLDP / CDP / STP
      (`bitfrost_core::l2`, new: the parser keeps non-IP payload, the classifier emits a
      device string `lldp <mac> <host:name> port <id>`); names: user name → mDNS / DHCP host
      name → OUI vendor / randomized note → address.
- [x] Internet: groups by provider (ASN, `bitfrost_core::asn`), owner
      (`bitfrost_core::orgs`, 136 curated suffixes of domains the organization runs itself)
      and TLD, key `O` cycles (toast, status line); "unknown" (dashed circle) for anything
      without data; groups on arcs in key-hash order, hosts in a sunflower by address.
- [x] ASN data: DB-IP IP to ASN Lite 2026-12 (CC BY 4.0, FSF-listed as GPL-compatible;
      iptoasn's PDDL scope was unclear), converted by `tools/asn/build.py` (stdlib only,
      merged ranges, varints, zlib: 2.58 MB, 83 557 AS, 413 112 v4 / 76 746 v6 ranges),
      embedded, decoded on first use (background warm-up when the scene opens, ~0.3 s debug).
      Attribution in the legend (`legend-topo-provider-body`), README, THIRD_PARTY_LICENSES
      (generator updated), `bitfrost diag`; refresh steps in `assets/asn/README.md`.
- [x] Edges = flows: ribbon width `0.005 + 0.008·log10(1 + B/s / 1000)` (≤ 0.045), class colour,
      fade 2 s after FIN / RST / 15 s idle; Internet flows through the gateway (far MAC = the
      gateway's): one ribbon per LAN host to the gateway with the summed throughput, one per
      flow from the gateway out; multicast / broadcast = dashed lines to the group rings.
- [x] Anomalies: the culprit from the note evidence (as the flocks' predator; marked packets
      keep it red), red disc + pulsing ring for 12 s; NewDevice = flashing yellow frame;
      Return = orange ring. Labels put them first.
- [x] Info card on click (host: a flow where it is the far side, so `N` names a LAN device;
      edge: its flow), `camera_hint` (front, from above), legend (22 elements, `assert_legend`),
      six languages, help (8, O), status line, sampling 1:N above 4 096 hosts / 4 000 flows.
- [x] Tests: model from real packets (gateway, sides, multicast edge, switch only after LLDP,
      AS15169 vs unknown), grouping keys (Google / unknown, .com / .cz), hosts stay and edges
      fade, same packets same map, arcs deterministic and on the LAN half, legend; GPU:
      silence comes to rest, deterministic demo, home seed, label non-overlap at 960/480 ×
      DPI 1/1.5/2, cards above labels, click opens a card; promo hides real identifiers
      (scene 8 added); anomaly_source: red hosts are exactly the culprits. VRAM / resize / layout
      tests cover it through `SceneKind::ALL`.
- [x] Tuned on both demos: home – 31 LAN devices around the TP-Link gateway, multicast row, the
      garage camera red during the port scan; office – the scanner (10.13.37.66), the
      ARP / LLMNR culprit (Dell 192.168.1.77) and the rogue DHCP router (GL.iNet 192.168.8.1,
      flashing frame) visible on the LAN half, 167 Internet peers. The demos' peers are in
      documentation ranges, so the provider key shows them as "unknown" (owner and TLD group
      them).

### 5. Trigram cube

- [x] Region guides: ASCII text box (0x20–0x7E), low-byte box (< 0x20), captions "ASCII text",
      "zero / low bytes", "uniform fog = encrypted or compressed" (`tri-printable` removed).
- [x] Point colour = origin of the sampled packet (`origin.rs`: LAN unicast, multicast /
      broadcast, Internet, unknown without a flow record); point layout `class | origin << 8`.
- [x] Live caption from the probe's classes of the last second: "88 % uniform: mostly encrypted
      · 7 % text · 5 % binary" ("mostly" from 60 %, else "mixed"; uniform = encrypted +
      compressed / media + high entropy).
- [x] `D`: split view – LAN cube (unicast + multicast) left, Internet right, each with title and
      caption (two param buffers, shader side filter and offset); camera distance follows.
- [x] Legend redone (17 elements: regions, origins, caption, split); tests for the caption.

### 6. Label size

- [x] Cause of the oversized labels on the VM: panel text was laid out in panel px but drawn in
      render-target px, so reduced mode (half render scale) doubled every label; text items
      are now scaled to the target (`scale_text_item`, test).
- [x] Font size = 9–13 logical px × display scale factor, ≤ 1/30 of the panel height, ≥ 9 px
      (`labelstyle::font_size`); the window passes `scale_factor` and follows
      `ScaleFactorChanged`; `snapshot --scale-factor`; overlay test at 1.0, 1.5, 2.0.

### 7. Texts and docs

- [x] Legend, help (D, O, 1–8), all six .ftl files (97 new ids, 12 changed, 9 removed – listed
      in `assets/i18n/REVIEW.md`), CHANGELOG, README (scenes, keys, labels, randomized MACs,
      attribution), SPEC 9.1, SCENES 2.2 and 4.3 (what is built, what is not yet).

### Measurements (this VM, llvmpipe, release, demo, 1280×720, 600 frames at 10 fps)

| Scene | home | office |
|---|---|---|
| Topology map | 132 ms (7.6 fps) | 106 ms (9.5 fps) |
| Flocks (for comparison) | 143 ms (7.0 fps) | 115 ms (8.7 fps) |
| Trigram cube (split off) | 129 ms (7.8 fps) | 260 ms (3.8 fps, 500k points) |

The software rasterizer dominates (GPU time ≈ frame time); the map costs no more than the
flocks.

### Notes for review (rc4)

- CI: green on 7d21c2b (fmt, clippy, tests on lavapipe, Windows check, Windows smoke test on
  WARP, cargo-deny). rc4 parts 1 and 2 had failed CI on the `watch_alloc` steady-state test
  (`devnames::same_name` allocated per announcement); fixed in part 3. Release run on tag
  v0.10.0-rc4: all five assets (Linux binary, .deb, .rpm, AppImage, Windows zip) published as
  the private pre-release "Bitfrost 0.10.0-rc4".
- The demos cannot show provider groups (documentation addresses have no AS); press `O` for
  owner / TLD. Real captures group by AS.
- Group names (AS / organizations / TLDs) are public data and stay visible in promo; stealth
  hides them like other names.
- Not built yet from SCENES 4.3: persisting the map to disk, device icon types, the scanline
  hologram shader.
- Labels at DPI 1.5 / 2.0 checked by the overlay test and snapshots, not on a real HiDPI
  screen; the reduced-mode fix explains the VM report but was not tried on that VM.

## rc5 – launcher menu, sound, quality presets, real-hardware fixes – done (v0.10.0-rc5)

### 1. Trigram streaks on Intel HD 520 (DX12)

- [x] Cause (best explanation, not reproduced here without that GPU): `quad_corner` indexed a
      local array with the vertex index; on Intel's DX12 path that becomes scratch memory, and
      garbage corners stretch the additive point quads across the panel (the overdraw explains
      84 ms GPU). Now computed from bit masks, no local array.
- [x] Previous positions always valid; swept streaks capped (`Prims::streak_start`, planetarium
      0.35, flocks 0.6 units per frame).
- [x] GPU cost: only the live ring range is drawn (8 s of points instead of 131,072 slots),
      points behind the camera are dropped.
- [x] Test `trigram_points_never_streak_across_the_panel` (90 frames, both profiles, every frame
      read back, lit pixels outside the cube box ≤ 40); with the old corner code it fails with
      2,322 pixels.

### 2. Video findings (GTX 1050 Ti, 1440p)

- [x] Waterfall: the history code was right; the floor was empty because a scene switch started
      a new empty waterfall (the video showed each scene ~10 s). Each panel now keeps the
      waterfall data in the background (`WfData`); test `history_keeps_every_row_of_the_window`.
- [x] Automatic framing (`OrbitCam::fit`, fill 86 %, 8 % hysteresis, 0.6 s glide, then at rest)
      for trigram, Yggdrasil, flocks and topology; test `fit_puts_the_box_inside_the_panel_and_stops`.
- [x] Trigram point size 2.2 px at 720p, scaled with panel height and DPI.

### 3. Demo providers, 3a. topology polish

- [x] `asn::DEMO_PROVIDERS` (11 fictional names, AS 64500–64510) for the documentation ranges,
      demo only (`Topology::set_demo`), "· demo data" on the group label and the card's provider
      line, legend item DEMO; test that the table covers only documentation ranges.
- [x] Group labels on their group, no divider, compact column layout, edges only to drawn nodes.

### 4. Launcher menu

- [x] `menu.rs`: pages Main, Demo, Live, Replay, Settings, Devices (+ one device), About; rows
      with keyboard (arrows, Enter, Esc, Home/End, Tab) and mouse (hover selects, click
      activates, wheel scrolls); text fields for the replay path and device names.
- [x] Background: the running feed; the panels render at 22 % scale without bloom while the menu
      is open (`GpuShared::set_blur`), plus a dark veil. Moving over the demo profiles switches
      the demo behind the menu (only when a demo runs).
- [x] `Launcher` trait (program side `launch.rs`): demo, live (`start_capture`), replay;
      interfaces from sysfs with the default route first; a failed start shows the error in the
      menu. A new feed resets every scene and table (`Viewer::reset_data`).
- [x] Settings saved to `settings.toml` (overrides `bitfrost.toml`, the command line overrides
      both); start mode menu / demo / live (live falls back to the menu with the error).
- [x] Devices: all `devices-*.tsv`, flags `no-return` / `not-known` as a seventh column;
      the running capture keeps flags changed meanwhile (`keep_flags`); return alerts skip
      `quiet_macs`, "not known" devices are left out of `remembered`. Hidden at stealth / promo.
- [x] About: truthfulness, limits, measured hardware, repo link (system browser), QR code
      (`qrcode`, EC level M) of the owner's address and copy to the clipboard (`arboard`).
- [x] Tests: navigation, replay path, device edits round trip, QR, dates, settings round trip;
      GPU test `launcher_menu_fits_every_page_size_and_language` (7 pages × 1280×720 en,
      640×360 de, 960×540 ja on llvmpipe, reduced mode).

### 5. Sound

- [x] Schemes Ambient / Retro / Minimal / Off (`Scheme`, `Msg::Scheme`); Ambient: chord from
      phase (0.02 / 0.5 / 5 Mbit/s, 60 % hysteresis) and the two strongest classes, filter
      260 Hz–6 kHz from throughput, pan from `Side::of_ip`; Retro: soft square beeps and
      high-passed clicks; Minimal: earcon and chime only.
- [x] Busy demo, 60 s: 12 chord changes (was 2), about 236 notes per minute.
- [x] `every_scheme_renders_cleanly`, `every_scheme_is_silent_without_input`; no-alloc and fuzz
      tests cover the new messages.

### 6. Quality presets

- [x] `quality.rs`: Low / Medium / High / Ultra; render scale and bloom, sampling budgets of
      trigram, planetarium, collider, Yggdrasil, trigram fade time. Automatic choice from the
      median GPU time of frames 31–90 (< 5 ms Ultra, < 11 High, < 20 Medium, else Low; reduced
      mode stays Low; without timestamps only a slow wall clock lowers it), step-down after 5 s
      below 27 fps, HUD badge + toast. Not measured while the menu is open. Snapshots fixed at
      High. Ultra is supersampling (1.5× render scale), not MSAA.

### 7. Hardware numbers

- [x] README and About: GTX 1050 Ti 60 fps at 2560×1440 all scenes; Intel HD 520 over 30 fps at
      Full HD in rain; WARP about 15 fps in reduced mode (the owner's measurements).

### Measurements (this VM, llvmpipe, release, demo home, 1280×720)

| Scene | frame time |
|---|---|
| Trigram cube | ~78 ms (was 129 ms in rc4: only the live range is drawn) |
| Topology map | ~66 ms |
| Waterfall | ~69 ms |
| Menu over the trigram cube | ~35 ms |

### Notes for review (rc5)

- CI: green on 6a25660 (fmt, clippy, tests on lavapipe, Windows check, Windows smoke test on
  WARP – which now starts into the launcher menu –, cargo-deny). The run on f8cf761 had failed
  on a race between the two device-name tests (shared generation counter); fixed in part 3.
- The streak cause is the best explanation from the code; it was not reproduced (no Intel GPU
  here). The new test fails with the old corner code on llvmpipe, which shows the failure mode,
  not the driver bug itself.
- The menu was checked in snapshots and tests, not on a real monitor; F10 on Windows is also
  the system menu key (winit delivers it to the window).
- The clipboard on Linux uses X11 (arboard without the Wayland feature); under Wayland it works
  through XWayland. The address is always shown as text under the QR code.
- Device flags from the menu apply from the next live start (the running Watcher keeps its
  lists), which the menu says.
- No listening test possible on this VM (no sound device); the schemes are verified by
  measurement (RMS, onsets, chord changes).

## rc6 – last fixes before the public release – done (v0.10.0-rc6)

Report from the rc5 test on Linux: the live run showed another machine of the network as this
host, and plain `bitfrost` started the demo directly (the menu only after Esc).

### 1. This host from the system

- [x] `bitfrost_core::identity`: `LocalIdentity` (interface, every address, default-route
      gateways, MAC) and `ThisHost` (origin System / Inferred / None; `is_this`,
      `is_gateway`, `addrs`, `gateways`). Live capture: the system decides, traffic never
      does; all interface addresses are this host.
- [x] Linux: getifaddrs for the addresses, `/proc/net/route` and `/proc/net/ipv6_route` for
      the default-route gateways of the interface (`sysinfo::identity`, parsers tested on
      sample tables). The live feed carries `Feed::identity`; the viewer resets `ThisHost`
      when the sources change (also after a launch from the menu).
- [x] Windows: GetAdaptersAddresses (with gateways) for `bitfrost diag` (live capture is
      Linux only, so diag is the only Windows consumer); cross-checked with clippy for
      x86_64-pc-windows-gnu, not run on Windows.
- [x] Shown on the Planetarium star ("this host · addresses"), on the Topology map ("this
      host" label on every node with one of its addresses; the gateway comes from the routing
      table and wins over the traffic's MAC vote), in the info card of a flow of this host
      ("This host", "Gateway") and in `diag`. Through the privacy level (stealth hides them).
- [x] Inference only without system data (replay, demo) or on a mirror port (the interface's
      addresses absent from 200 flow records): the private address that is the local side of
      the most flows, labelled "inferred from traffic". One flow of this host switches back
      to the system identity.
- [x] Tests with fake interface data: a host that talks 500× more is not this host, IPv6
      addresses included, gateway from the table, replay and mirror inference
      (`identity::tests`), the label text and privacy (`hosts::tests`), diag lines.
- [x] No address from the report is in the repo; test data uses 10.x, documentation ranges
      and fd00::/8.

### 2. Launcher menu first

- [x] Cause: the desktop entry ran `bitfrost demo`, and the AppImage's AppRun added `demo`
      without arguments – both skipped the menu. Now plain `bitfrost`.
- [x] `start_plan`: the menu unless Settings → start mode is demo or live; a fresh install
      (no `settings.toml`, `Config::default().start == Menu`) shows the menu. Test
      `start_without_a_mode_shows_the_menu_first` also checks the desktop Exec line and AppRun.
- [x] The menu is open and the background blurred from the viewer's constructor; the truth
      test `launcher_menu_is_the_first_frame_at_start` checks the first rendered frame
      (`SnapshotReport::menu_first_frame`).

### 3.–4. Docs

- [x] README: "This host" section; Windows builds provided as is, built and smoke-tested in CI
      only, not tested by the author on real hardware, feedback via issues; Linux primary
      (also in the Windows zip's README.txt and Limits). Man page, CHANGELOG, REVIEW.md
      (4 new ids).

### CI and release

- [x] CI on c2c21ae green (clippy + tests Linux, Windows check, smoke test Windows without a
      GPU, rustfmt, cargo-deny); release workflow for v0.10.0-rc6 green; private pre-release
      "Bitfrost 0.10.0-rc6" with all five packages; repository still private.
- [ ] Found after the release: the Windows exe grew from 27 to 35 MB because it holds the
      Noto Sans SC font (8.3 MB) twice (rc5: once). `font::SC_FONT_BYTES` is a `pub const`
      over `include_bytes!`, so each use site may get its own copy, and the MSVC linker did not
      merge them after the code moved between codegen units. Harmless at run time; fix for the
      next release: make `FONT_BYTES` / `SC_FONT_BYTES` `static` (one copy) and check the size.

## rc7 – mirror port (observer) mode – done (v0.10.0-rc7)

Case: the capture interface hangs on a switch mirror / SPAN port, sees only other hosts'
traffic and has no address or only a quiet management address. "This host" must not be invented.

### 1. Capture mode

- [x] `bitfrost_core::netmodel`: `Mode` auto / host / mirror, `NetModel` in the classifier
      (it needs every packet), `NetSnapshot` published through a `Shared` handle in
      `Feed::net` (at most once a second of source time, at once on a mode change).
- [x] auto: mirror when the interface has no address (`Why::NoAddress`, at once) or when
      less than `mirror_share` (2 %) of the packets of a 30 s window involve its own
      addresses (`QuietAddress`; ≥ 2 % `OwnTraffic`). A window decides once it holds
      200 packets and every later window again, so the mode follows the traffic
      (test: host traffic, then 70 s of backbone → mirror). Packets = IP and ARP frames.
- [x] Replay (no interface): one address on ≥ 80 % of the unicast packets = host capture
      (`Dominant`, rc6 inference stays), else mirror (`NoDominant`). The demo stays host
      mode (`Why::Demo`).
- [x] `--mode`, `--gateway`, `--local-net` on `run`, `watch`, `replay`, `snapshot --replay`
      (and the launcher's live/replay starts); `[capture] mode / mirror_share / gateway /
      local_nets`. They travel in `WatchConfig::capture` to every source.
- [x] HUD source line "live eth1 · mirror port · its addresses in 0.0 % of the packets",
      the key help's last line, the log on every change, `bitfrost diag` (configured mode,
      what each interface starts with – addressless ones: mirror – and the overrides; diag
      does not capture, so it cannot know the traffic test's result).

### 2. No "this host" in mirror mode; the gateway as the centre

- [x] `ThisHost::set_mirror`: no addresses, `is_this` false, no routing-table gateway. rc6's
      "mirror port ⇒ infer this host after 200 flows" is gone (the rc6 test was changed
      accordingly: it now checks that mirror mode has no this host and that host mode
      brings the system identity back).
- [x] Gateway inference: per MAC the distinct off-subnet addresses reached behind it
      (destination behind the frame's destination MAC, source behind the source MAC);
      candidates need ≥ 3 and ≥ 10 % of the busiest; at most 4. Confirmed by the DHCP
      router option + the ARP binding of that address (`dhcp`, `arp` flags); a DHCP router
      whose ARP binding is seen counts even before traffic through it. Overrides replace
      the inference (IP → MAC from ARP or a flow; MAC → its address).
- [x] Planetarium centre: "gateway · 10.20.0.1 · inferred", or "observed network · no
      gateway inferred". Topology hub = the first gateway ("gateway · inferred"), further
      gateways labelled in place. Info card of a flow of or through a gateway (mirror mode):
      "Gateway" + "Evidence" (off-subnet count, DHCP router option, ARP / "given with
      --gateway"). Through the privacy level.

### 3. Local networks

- [x] `LocalNets`: link-local / loopback always; explicit `--local-net` = exactly these;
      else private ranges ∪ every IPv4 address named by ARP ∪ DHCP lease subnets (yiaddr +
      mask option). Used by the classifier (local side of a flow), the Watcher (explicit
      nets: gateway vote, foreign DNS), and on the viewer thread through a thread-local
      (`netmodel::is_lan`, set from the snapshot): scene origin colours, Topology sides,
      sound stereo side, info card device test, host names.

### 4. RTT, Watcher

- [x] In mirror mode every flow uses the mirror RTT vantage (`RttStats::mirror`, card text
      "between the two hosts (mirror port …)" from M3b). The Watcher already sees every
      packet; tests check NewDevice for a late host's MAC and that every observed MAC is in
      `seen_devices` (known-devices memory, return notices are per MAC).

### 5. Tests (`bitfrost_probe::mirror`, fixtures generated in memory)

- [x] Backbone without the capture host (mirror, gateway with DHCP + ARP evidence, /24 learned,
      mirror RTT, flow orientation, NewDevice, seen devices); quiet management address
      (1 % → mirror, 5 % → host, threshold 0.2 % → host); two gateways; no gateway;
      `--gateway` IP / MAC (also the Watcher's gateway) and `--local-net` (orientation
      across the split /28), `--mode host`; office host capture stays host (live and
      replay), backbone replay is mirror; re-evaluation; publication through `Shared`.
- [x] Viewer: centre label (gateway / observed network / stealth), evidence text, mode
      text, `Origin` and the sound side under `--local-net`, back to host mode
      (`hosts::tests`); Topology hub and second gateway from a two-gateway capture.
- [x] The rc6 host-mode tests pass unchanged except the mirror half of
      `replay_and_mirror_ports_are_inferred` (now `replay_is_inferred_and_mirror_mode_has_no_this_host`).
- [x] The fuzz test `reader_never_panics` found an overflow in the window clock (timestamps
      near u64::MAX): saturating arithmetic, a clock that jumps back starts a new window.

### 6. Fonts embedded once

- [x] `FONT_BYTES` / `SC_FONT_BYTES` are `static`. Sizes: see "CI and release" below.

### 7. Docs

- [x] README "Mirror port" (switch SPAN setup in general terms, `--promisc`, what is
      inferred, overrides, legal note reference), "This host" and Planetarium text,
      Configuration; man page; example config `[capture]`; CHANGELOG; six languages (20 new
      ids, 3 changed legend texts: star, topology gateway); REVIEW.md.

### CI and release

- [x] Local: `cargo clippy --workspace --all-targets -D warnings` (also for
      x86_64-pc-windows-gnu), all 382 tests green (truth tests 22 min on llvmpipe).
- [x] CI on ce2c5bf green (clippy + tests Linux, Windows check, smoke test Windows without a
      GPU, rustfmt, cargo-deny); release workflow for v0.10.0-rc7 green; private pre-release
      "Bitfrost 0.10.0-rc7" with all five packages; repository still private.
- [x] Sizes after the `static` fonts (each font now once in every binary, checked by
      searching the font bytes):

      | Package | rc5 | rc6 | rc7 |
      |---|---|---|---|
      | bitfrost.exe (in the zip) | 27 MB | 35 MB | 27.2 MB |
      | Windows zip | 33.4 MB | 47.9 MB | 33.3 MB |
      | Linux binary | 37.8 MB | 37.6 MB | 28.0 MB |
      | .deb | 20.1 MB | 20.0 MB | 13.8 MB |
      | AppImage | 25.4 MB | 25.3 MB | 17.4 MB |

      The Linux binary held the Noto Sans SC font twice already in rc5; it drops by the same
      8–9 MB.
- [x] Visual check (release build, snapshots of generated mirror captures): HUD
      "mirror port · replay: no address dominates", Planetarium centre "gateway · 10.20.0.1 ·
      inferred", Topology hub "gateway · inferred", LAN-only capture "observed network · no
      gateway inferred"; office.pcap still "this host · 192.168.1.10 · inferred from traffic".

### Notes for review (rc7)

- The 2 % rule counts IP and ARP frames whose sender or target is an interface address;
  broadcast from the capture host (its own ARP, DHCP) counts as its traffic.
- On a mirror port the NIC needs `--promisc` to receive frames for other MACs; Bitfrost
  does not switch it on by itself (it needs CAP_NET_ADMIN), the README says so.
- ARP-named addresses are LAN even when public (on-link by definition); proxy ARP would
  pull remote addresses in – `--local-net` overrides.
- The Watcher uses only the explicit `--local-net` nets, not the ARP/DHCP-learned ones.
- `bitfrost watch` prints no mode line (the HUD and diag do).

## Watcher2-1 – unencrypted logins and DNS tunnels – done (v0.12.0-rc1)

### 1. CleartextLogin (`watch/login.rs`)

- [x] Streaming recogniser written from the RFCs: HTTP Basic (any TCP port, heads split over
      segments, `user:pass@` targets), FTP (21), POP3 (110), IMAP (143), SMTP (25, 587),
      Telnet prompt (23). TLS records from the client close the flow as encrypted, so a
      successful STARTTLS never alerts and a refused one does. Anonymous FTP, challenge-response
      logins and a host talking to itself do not alert.
- [x] **Privacy.** Keywords are matched in place with a bit mask of candidates; no byte, name or
      length is ever buffered. Evidence: protocol, client, server, port. A packet with a login
      has no `Event.sample`, no `PayloadSample`, a fixed class and entropy, and its strings are
      not parsed. Found on the way: until now the first payload bytes of such packets went to
      the rain glyphs and the trigram cube, and a URL with `user:pass@` to the ticker.
- [x] "Not even its length" was decided strictly: `Event.len` of such a packet is a constant
      64 (rounding up to 64 was tried first; the test with two password lengths showed the step
      at a boundary). The byte counters are off by that much for these packets (SPEC 2.7). A
      password typed over Telnet is still one packet per key, shown as packets.
- [x] Marker tests: every login fixture with a unique user name and password; no 5-byte piece,
      plain or in any Base64 form, in events, strings, evidence, flow records, payload samples,
      DNS samples, the log at trace level and the devices file
      (`bitfrost-probe/tests/login_marker.rs`), in `bitfrost watch` text, `--json`, its log and
      written files (`bitfrost/tests/watch_fixtures.rs`), nor in any text the window draws in
      all eight scenes at privacy lab (`bitfrost-view/tests/login_marker.rs`).
- [x] One incident per client, server and protocol; a table of 512 keys keeps repeats as a
      counter even when the incident itself was evicted.
- [x] Snaplen: command lines of the login ports fit in 512 B, so no port is extended. HTTP heads
      of PROPFIND / PROPPATCH, DELETE, OPTIONS, PATCH and REPORT are now captured long (a WebDAV
      fixture had its `Authorization` after 512 B). At most five more BPF comparisons per
      packet; the bytes kept of the synthetic office capture are identical (31.5 MB, 71 516
      packets). `bench`, callgrind, two more passes over 10 160 packets: 268.7 M
      instructions in 0.11.0, 269.1 M now (+0.1 %). Wall clock, 9 interleaved runs of 5 passes on
      a machine with load ~97: median 0.36 Mpps (0.20–0.72) before, 0.61 Mpps (0.39–1.09) after –
      noise, no slowdown visible.

### 2. DnsTunnel (`watch/tunnel.rs`)

- [x] Per client and registered domain, sliding window 6 × 20 s, 512 slots: ≥ 40 names, ≥ 50 %
      encoded-looking names, ≥ 30 % TXT / NULL / CNAME questions, ≥ 16 KiB carried. At least
      three of the four must hold; a test shows that no single one alerts. Config:
      `dns_tunnel_names`, `dns_tunnel_bytes`, `dns_tunnel_ignore` (seven documented entries).
- [x] Look-alike fixtures, all quiet: CDN, cloud, DNSBL / mail reputation, antivirus, reverse DNS,
      mDNS, DNS-SD, SPF / DKIM / DMARC, tracking subdomains, mixed-case (0x20) names.
- [x] DoH and DoT are not covered: said in the legend, the rule text, README, SPEC and man page.

### 3. Display

- [x] Yggdrasil marks the tunnel's branch red for 60 s after its last note and labels the domain
      with the client; the names under it (encoded data) get no labels. A tree opened later by
      the kiosk shows it too. Legend entry. The client is the anomaly source in every other
      scene (`anomaly_source.rs`). Kiosk: DnsTunnel → Yggdrasil, CleartextLogin → topology.
- [x] Settings → Detectors: every detector on / off, at once for the running source
      (`watch::switches`), saved as `[watch] disable` in `settings.toml` once changed there.

### 4. Office demo

- [x] A workstation logs in to an old file server over FTP at 75 s (then every ~100 s: only the
      counter rises); the compromised workstation tunnels under `example.net` from 62 s for
      75 s, found at 72 s, again every 240 s. Real frames through a real `Classifier` inside the
      generator (flow records, DNS messages, detectors), with their own random generator, so the
      rest of the demo is packet for packet as before. The home demo stays calm (10 min, none).
- [x] **Pinned kiosk sequence changed** (office, 600 s): at 129 s and 369 s Yggdrasil shows the
      DNS tunnel where the planetarium showed another port scan; from there the scans and the
      topology map swap turns. The login at 75 s finds the topology map on screen and only
      relabels it. The tunnel lasts 75 s so that its branch is still red when its turn comes.
      Home: unchanged.
- [x] **Pinned camera sequence unchanged** (office, 300 s): both alerts come while the LLMNR
      responder is held (69–89 s), and the newer new-device alert (83 s) is next. Checked, not
      changed; the comment in the test says why.

### 5. Fixtures and false positives

- [x] New captures `cleartext-logins.pcap`, `dns-tunnel.pcap`, `dns-lookalikes.pcap`, generated,
      documentation addresses and reserved example names only. `bitfrost watch --json`: 21 of 21 logins,
      5 of 5 tunnels, 0 on the look-alikes.
- [x] Existing captures: **0 false positives**. `office.pcap`, `two-ifaces.pcapng` and
      `cooked-sll2.pcap` each give one CleartextLogin, a true one: their generated FTP session
      sends `USER` and `PASS`. No DnsTunnel on any. (`two-ifaces.pcapng` also gives an mDNS
      name warning of the older detector, the same as in v0.11.0.)
- [x] Found by CI (a fast runner): `bitfrost watch --replay` read a file faster than its output
      loop drained the string ring (1024), and notes were dropped. The replay of `watch` now waits
      for the reader, and the end of a file gives the last counters (`Classifier::finish`).

### 6. Real window

- [x] Release binary under Xvfb (openbox, lavapipe), office demo: both alerts in the anomaly box
      ("password sent unencrypted · FTP · 192.168.1.42 → …" at 1:13, "looks like a DNS tunnel
      192.168.1.77 → example.net" at 1:10), the login client red on the topology map, the
      tunnel's branch red on Yggdrasil; a screenshot of each.
- [x] Kiosk with the release binary at a fixed step (`snapshot --kiosk`, 136 s): planetarium,
      topology map, Yggdrasil (DnsTunnel). In the live window on the loaded machine (below 10
      frames per second) the window's clock runs slower than the demo's and the queue's timing
      shifts (known since v0.11.0).

- [x] Settings → Detectors in the same window, by keyboard: "Unencrypted login" off is saved in
      `settings.toml` and the running demo gives no login alert, the DNS tunnel still comes.

### 7. CI and release

- [x] Local: clippy (Linux and the Windows target), fmt, cargo deny, every test program, all 38
      truth tests.
- [x] CI run 51174162896 (f16ca61) failed on Linux: the lost notes of a fast replay, see 5. CI run
      51177469884 (17da6d4): green on Linux and Windows, no wgpu test skipped.
- [x] Release run 51179307217 (tag v0.12.0-rc1): pre-release "Bitfrost 0.12.0-rc1", notes from
      the CHANGELOG. Checked anonymously: all five packages download, the binary runs and finds
      21 of 21 logins, `releases/latest` stays v0.11.0.

## Kiosk-final – kiosk mode on a real X server – done (v0.11.0)

### 1. Labels avoid the HUD of their own frame

- [x] `Viewer::frame` is split: ingest, tick and camera for every panel, then `Hud::build`
      (once), then the labels and `renderer.prepare`. The labels avoid `Hud::boxes` where this
      frame draws them, so a box that appears, grows or moves is never covered, not even for
      one frame. The burn-in compensation (`burn_prev`, `hud_shift`) is gone with it.
- [x] `SnapshotOptions::labels_every_frame` checks every box in every frame (it used to skip
      the boxes that changed for a layout reason). `labels_never_cover_each_other_or_the_hud`
      uses it; the new `labels_avoid_the_hud_boxes_of_their_own_frame` runs the office demo
      without the burn-in shift for 40 s (anomaly box growing, kiosk badge changing, an info
      card opened by a click). Both are one test per scene now. Mutation run: on the old
      code both fail (the card covered in the frame it opened, the anomaly box in the frame
      it grew); on the new code all 13 pass.

### 2. Verified on a real X server

Release build under Xvfb (1280×720) with openbox and lavapipe, driven by xdotool (XTEST),
read with xprop / xwininfo / XFixes; every run with its own empty `XDG_CONFIG_HOME`.

- [x] `bitfrost --kiosk demo`: `_NET_WM_STATE_FULLSCREEN`, geometry 1280×720 at 0,0, no menu;
      the pointer is hidden at start, shows on motion and hides 3.1–3.4 s after it; F10 and
      Esc open the menu (pointer visible), Esc in the menu returns to the fullscreen kiosk.
- [x] First 2 minutes: port scan → planetarium about 20 s after start, rotation → topology map
      before 2 min (the machine was loaded; the simulated clock runs slower than real time
      when frames take longer than its step limit).
- [x] Quiet hours, local time 23:30 through `TZ`, against a run at 12:00: the HUD title at 0.59
      of the code values (0.3 of the light), full brightness during the port scan's hold,
      dimmed again after it. Sound: an ALSA `file` device recorded what the app plays –
      at noon a peak of 0.20, at 23:30 only zeros.
- [x] Language with an empty config directory: `LANG=cs_CZ.UTF-8` Czech, `LANG=fr_FR.UTF-8`
      English.
- [x] Found and fixed: on X11 a fullscreen start showed a decorated 1600×900 window until the
      first slow frame was done (9 s here; winit asks for fullscreen only after the first
      visibility event). `WindowState::fs_show`: no frame is drawn until the window is
      visible, at most `FS_SHOW_WAIT` = 1 s; now fullscreen the first time it is seen mapped.
- [x] Found and fixed: the event log showed "tag-ANOM" (the message id is lower case);
      `hud::tag_id`, test `every_ticker_tag_exists`.

### 3. CI and release

- [x] Local: rustfmt, clippy `-D warnings` (Linux and x86_64-pc-windows-gnu), cargo-deny, all
      452 tests green (1 ignored).
- [x] CI 50916166241 (master) on 9fa559b: rustfmt, clippy + tests (Linux), check (Windows),
      smoke test (Windows, no GPU), cargo-deny – all success.
- [x] Release run 50918226438 (tag v0.11.0): normal release "Bitfrost 0.11.0", latest, notes
      from CHANGELOG – linux-x86_64 (28,361,784 B), windows-x86_64.zip (33,532,757 B),
      AppImage (17,562,104 B), rpm (14,997,186 B), deb (14,030,904 B).
- [x] Checked anonymously (curl without a token): `releases/latest` → v0.11.0, all five
      packages downloaded with the published SHA-256, every README release link HTTP 200;
      the binary says `bitfrost 0.11.0 beta`.

### Notes for review (kiosk-final)

- Xvfb is a real X server but not a real monitor or GPU: vsync, multi-monitor setups,
  Wayland and other window managers are not covered.
- On a software renderer the window appears only after the first frame (2–18 s here,
  depending on the load); the log is the only sign of life until then.

## Kiosk-2 – kiosk mode, part 2 – done (v0.11.0-rc2)

### 1. Director camera (SCENES 7.2, 0.1/9)

- [x] `bitfrost_view::kiosk_cam::CamDirector`, pure logic on the simulated clock: picks a
      subject by identity, never by position – the source of a new anomaly (warning or
      alert: the culprit from the Watcher note; floods without a culprit – SYN flood, RST
      storm, MAC flood – the flow with the most marked packets of the last 10 s; a new
      device as `NewDevice`), else the busiest flow of the last `BUSY_S` = 10 s when it
      carries ≥ 25 % of the bytes and ≥ 100 kB, else the overview. Holds: every subject
      ≥ `MIN_HOLD_S` = 12 s, an anomaly's source `ANOMALY_FOLLOW_S` = 20 s; only a new
      anomaly cuts a calm subject; a busier flow takes over only with 1.5× the bytes; a
      second anomaly waits for the hold (dropped after 20 s); `Return` notes move nothing.
- [x] Each scene resolves the identity to where it draws it (`Panel::locate`): planetarium
      planets (host or a flow's far end, only drawn 1:N ones), topology nodes (address,
      MAC, a flow's far then near end; sampled-out hosts excluded), flocks birds (flow) and
      predators (host), Yggdrasil leaves (the flow's name). The trigram cube has bytes but
      no hosts at a place: always the overview (no invented target). Waterfall and
      collider keep plain automatic framing.
- [x] Camera: `OrbitCam::fit_glide` (automatic framing with its own glide time) fits a box
      of 30 % of the overview's extent around the object, or the overview box; its first
      fit is always the overview (the starting pose). The planetarium has no framing:
      `OrbitCam::follow` glides target and distance (½ of the default) and back. Glide
      1/e = 2.5 s; both stop exactly on the goal (still screen without data).
- [x] HUD: the kiosk badge adds what the camera *does* follow – "following: Port scan
      source", "following: new device", "following: busiest flow", or "overview" when the
      scene does not draw the subject. `[kiosk] director_camera` (default true).
- [x] Tests (`tests/kiosk.rs`): the subject sequence of the first five minutes of the office
      demo through the real generator and detectors at 10 Hz (16 changes, exact times and
      subjects; hold times checked), a silent demo never moves the camera; unit tests for
      even traffic, followed / held / replaced flows, anomaly cut-in, floods, waiting
      anomalies; the camera's glide and stop.

### 2. Quiet hours (SCENES 7.7)

- [x] `kiosk::QuietHours` ("22:00-07:00", wraps over midnight, "" = off; config errors for
      bad ranges) and `kiosk::Night`: in quiet hours the target brightness is
      `quiet_brightness` (default 0.3, 0.05–1), else 1; an anomaly hold
      (`Director::anomaly_on_screen`) lifts it to 1 (1/e 0.3 s), it dims back slowly
      (1/e 4 s). The local clock is `ViewOptions::local_clock` (minutes after midnight,
      read once a second): `localtime_r` on Unix, `GetLocalTime` on Windows; snapshots
      never read the clock (`snapshot --local-time HH:MM` fakes it).
- [x] Brightness multiplies the panels' output (`PostGpu::brightness` in `post.wgsl`), the
      scene labels and the HUD text; the menu stays readable. The sound is muted by
      `Audio::set_quiet` (a separate gate: the user's M on/off is kept and restored; HUD
      "sound: muted (quiet hours)"); it stays muted during the anomaly lift.
- [x] Tests with a fake clock: parsing and the midnight wrap; an evening → night → anomaly
      at 03:00 → morning walk (levels, mute, lift and dim back); no clock / off = never
      quiet. Through the real viewer (`truth::kiosk_quiet_hours_dim_and_an_anomaly_lifts_them`):
      office demo at 23:00 vs noon – 0.3 of the light at 8 s (≈ 0.58 of the sRGB code
      values, measured 0.65), full brightness during the port scan's hold at 14 s.

### 3. Burn-in protection

- [x] `bitfrost_view::burnin`: kiosk mode shifts the whole HUD every `STEP_S` = 180 s along a
      ring of nine offsets (no shift first; 3 px at 1080p, scaled with the HUD, always
      well inside its 18 px margin), applied inside `Hud::build` to the text, the boxes and
      the clickable anomaly rows alike (the legend and help overlays are not shifted).
      `Dimmer`: a HUD box whose content (glyphs, positions, colours) has not changed for
      `DIM_AFTER_S` = 600 s dims over 60 s to 70 %, back at once on a change.
- [x] Labels are placed before the HUD of their frame: they now avoid the last frame's
      boxes moved by this frame's shift (`burn_prev`), else a shift step put a label under
      a box for one frame (shown by a mutation run: the test fails without it).
- [x] Tests: offsets and phases, dimming ramp and reset; `overlays_do_not_cover_each_other`
      with the longest kiosk badge (scene, anomaly, camera, quiet hours) in en/ja/de at
      every offset and without kiosk mode, boxes inside the window; the GPU test
      `labels_never_cover_each_other_or_the_hud` at DPI 1.0/1.5/2.0 with the HUD shifting
      every frame (`burn_step_s` = one frame, 50 frames = every offset five times) and the
      labels checked after every frame (`SnapshotOptions::labels_every_frame`).
- [x] Found by the new test: the HUD badge row was one line and reached past the left edge
      with a long kiosk badge at 2560 px; it now wraps onto right-aligned lines (between
      badges, a too long badge by words). A single line looks exactly as before.

### 4. Settings and docs

- [x] Settings → Kiosk mode (`Page::Kiosk`, `snapshot --menu kiosk`): a row per scene (in /
      out of the rotation with its place; the last one stays), time per scene, anomaly
      hold (lists of steps), director camera, quiet hours from (past 23:30 = off) / until
      (half hours, never equal), quiet brightness (10 % steps). `menu::step_kiosk` is pure
      and tested. A running kiosk takes changes at once (`Director::set_config`, the scene
      on screen stays).
- [x] `settings.toml` gets a `[kiosk]` table only once the Kiosk page changed something
      (`UiSettings::kiosk_set`), so a hand-written `[kiosk]` in the config is not frozen;
      when present it wins over the config's keys it names. `[kiosk]` keys
      `director_camera`, `quiet_hours`, `quiet_brightness` in the config parser and the
      example config.
- [x] Legend items `kiosk-camera`, `quiet` and `burnin` (the last two say "screen care, not
      data"), help line, all six `.ftl` files (30 new ids, `help-kiosk` changed;
      REVIEW.md), README "Lobby screen", man page, CHANGELOG.

### CI and release

- [x] Local: rustfmt, clippy `-D warnings` (Linux and x86_64-pc-windows-gnu), cargo-deny,
      `cargo test --workspace` 438 passed (1 ignored; truth tests ~20 min on llvmpipe).
- [x] Visual check (release build, `snapshot --kiosk --demo --profile office`, 960×540): at
      20 s the planetarium with the camera on the scanner (rogue body at the centre), badge
      "KIOSK · Planetarium · anomaly: Port scan · following: Port scan source"; at 8 s
      with `--local-time 23:30` the rain dimmed with "· quiet hours"; at 80 s the topology
      map on its LLMNR hold with "overview" (the responder is not on the fresh map yet –
      the badge says what the camera does); the Kiosk page fits the window.
- [x] CI 50508085644 (master) and 50509127599 (tag) on e660e33: rustfmt, clippy + tests
      (Linux), check (Windows), smoke test (Windows, no GPU), cargo-deny – all success.
- [x] Release run 50509127440 (tag v0.11.0-rc2): pre-release "Bitfrost 0.11.0-rc2"; latest
      stays v0.10.0 – linux-x86_64 (28,358,712 B), windows-x86_64.zip (33,842,741 B),
      AppImage (17,553,912 B), rpm (14,994,608 B), deb (14,029,848 B); every asset HTTP 200
      anonymously.

### Notes for review (kiosk-2)

- Fixed in kiosk-final: a HUD box that appears, grows or moves for a layout reason
  (the anomaly box, a panel title) is avoided by the labels from the next frame on, so for
  one frame a label can touch it. The per-frame label check therefore covers the boxes
  the burn-in shift alone moved; the last frame checks everything as before.
- `quiet_brightness` is a share of the light (linear); on the screen 0.3 looks like about
  60 % of the code values.
- The director camera, quiet hours and the burn-in shift act on the first panel / the
  window in kiosk mode only; outside kiosk mode nothing changes.
- The office demo stages an anomaly every 20 s, so its camera mostly follows anomaly
  sources; the home demo leaves more room for the busiest flow.
- Verified only with snapshots on llvmpipe, not on a real lobby screen; the Windows local
  time path is checked by clippy for the Windows target only.

## Kiosk-1 – system language and kiosk mode, part 1 – done (v0.11.0-rc1)

### 1. Language from the system

- [x] `bitfrost::locale`: without `--lang` and without a language in the config or
      `settings.toml`, the UI language comes from `LC_ALL`, `LC_MESSAGES`, `LANG` (the first
      one set and not empty, as for gettext) or `GetUserDefaultUILanguage` on Windows; one of
      the six languages, else English (also for `C` / `POSIX`, and for `zh_TW` / `zh_HK`:
      Traditional Chinese is not Simplified). `bitfrost watch` uses the same rule.
- [x] An explicit choice wins and is remembered: `ViewOptions::lang_explicit` (set by
      `--lang`, the config, Settings, and by changing the language in Settings or with F2);
      `settings.toml` gets `language = …` only then, so a language taken from the locale
      follows a later change of the locale instead of being frozen by the first save of any
      other setting. The example config's `language` is commented out for the same reason.
- [x] Tests with fake environment values: locale names (encodings, modifiers, regions,
      C/POSIX, Traditional Chinese), precedence LC_ALL > LC_MESSAGES > LANG, empty values
      skipped, an unsupported language gives English; Windows LANGIDs; flag > config >
      system; the settings round trip without a chosen language.

### 2. Kiosk mode

- [x] `--kiosk` (a global flag: `bitfrost --kiosk`, `demo --kiosk`, `run --kiosk`,
      `replay --kiosk`, `snapshot --kiosk` for checks; other commands refuse it) and
      Settings → start mode "kiosk" (`StartMode::Kiosk`, saved as `start = "kiosk"`).
- [x] Without a command: live capture on the default-route interface; when it cannot
      start (no capability, Windows) the demo of the last profile, marked DEMO, with a
      warning in the log – a lobby screen has nobody to answer the menu.
- [x] Fullscreen, no menu at start; the pointer hides `CURSOR_HIDE_S` = 3 s after the last
      movement and shows while it moves or over the menu (`WindowState::kiosk_pointer`);
      the corner hint "? = help  L = legend" stays; F10 / Esc open the menu, Q quits.
- [x] Privacy: `--privacy`, else the config / Settings, else office (`start_privacy`).

### 3. Scene rotation

- [x] `bitfrost_view::kiosk::Director`, pure logic on the viewer's simulated clock (stops in
      bullet time, not stepped behind the menu): playlist (default rain, planetarium,
      topology, Yggdrasil, flocks), `dwell` 90 s, `anomaly_hold` 60 s, `[kiosk]` in the
      config (unknown scenes, an empty list, a dwell under 5 s are errors).
- [x] Content per scene from what arrived in the last `CONTENT_S` = 60 s: rain any event,
      Yggdrasil plain DNS messages, the trigram cube payload samples, the others network
      packets. A scene without content is skipped, the current one is left early when it
      runs empty, and with no content anywhere nothing switches (silence test).
- [x] Anomalies: only new warnings and alerts (not updates, info or notice, the same rule as
      for the scenes). `scene_for`: port scan → planetarium (rogue body), SYN flood / RST
      storm → flocks (predator), new / returning device, ARP spoofing, rogue DHCP / RA,
      LLMNR poisoning, MAC flood, foreign DNS → topology (marked node), DNS tunnel
      (reserved) → Yggdrasil. Switch at once, hold ≥ 60 s, then the playlist goes on after
      the scene it left. During a hold an anomaly for the same scene only relabels it and
      one for another scene waits (one per scene, at most 4, dropped after `anomaly_hold`).
      First version extended the hold on a same-scene anomaly: the office demo's port scans
      (every ~35 s) then held the planetarium for ever and starved the LAN anomalies.
- [x] Crossfade `FADE_S` = 0.8 s: `Panel::set_scene` returns the old renderer; the panel
      keeps it in `fade_from` and composites its last frame (no text) under the new scene,
      which is mixed over it with a constant-blend composite pipeline
      (`GpuShared::p_composite_mix`, `gpu::CONSTANT_MIX`); dropped on resize, release and
      degrade.
- [x] HUD badge first in the top-right row: "KIOSK · Planetarium · anomaly: Port scan" /
      "· rotation" / "· chosen with a key" (a scene key restarts the dwell); legend item
      `kiosk` (Common::Kiosk) in every scene; a help line in kiosk mode.
- [x] Tests: the rules (rotation, skipping, leaving an empty scene, hold, relabel, waiting
      and dropped anomalies, keys, no data); the first 10 minutes of the office demo
      (planetarium and topology take turns every 60 s on the demo's anomalies) and of the
      home demo (rotation, interruptions, a relabelled hold at 153 s) through the real
      generators and detectors at 10 Hz; the silent demo never switches.

### 4. Autostart and docs

- [x] `packaging/bitfrost-kiosk.desktop` (`Exec=bitfrost --kiosk`, for
      `~/.config/autostart/`; not installed by the packages); README "Lobby screen" with the
      same entry (a test compares them), the `[kiosk]` keys and the rotation rules; README
      Languages, Quick start, Launcher menu, Configuration; man page `--kiosk` and the
      language default; `config/bitfrost.example.toml` `[kiosk]`.
- [x] Legend, help, all six `.ftl` files (8 new ids, `menu-set-start-hint` changed;
      REVIEW.md), CHANGELOG. Version 0.11.0.

### CI and release

- [x] Local: clippy `-D warnings` (Linux and x86_64-pc-windows-gnu), rustfmt, cargo-deny,
      all 422 tests green (1 ignored; truth tests 17 min on llvmpipe).
- [x] Visual check (release build, `snapshot --kiosk --demo --profile office`): rain until the
      port scan at 9.1 s, then a crossfade into the planetarium with the scanner as the rogue
      body; badge "KIOSK · Planetarium · anomaly: Port scan", corner hint kept. Silence test
      with `--kiosk --traffic 0` still; the Settings page fits in en, cs, ja.
- [x] First CI on 6b64580 failed: cargo-deny (owned_ttf_parser 0.25.1 and serde_core 1.0.229
      yanked since v0.10.0), the Windows check (the README test did not expect a CRLF
      checkout), and an old flake in the promo test (the random promo key made a fake IPv6
      group spell "2026", a path part of office.pcap). Fixed in d2d9ee8: owned_ttf_parser
      0.25.3, serde 1.0.230, ab_glyph 0.2.33 (0.2.32 does not build with the new
      owned_ttf_parser), CR stripped in the test, a plain word inside an IPv6 address no
      longer counts as a leak (`token_matching` test).
- [x] CI 50478316984 (master) and 50479386000 (tag) on d2d9ee8: rustfmt, clippy + tests
      (Linux), check (Windows), smoke test (Windows, no GPU), cargo-deny – all success.
- [x] Release run 50479386041 (tag v0.11.0-rc1): pre-release "Bitfrost 0.11.0-rc1"; latest
      stays v0.10.0 – linux-x86_64 (28,193,776 B), windows-x86_64.zip (33,645,051 B),
      AppImage (17,496,568 B), rpm (14,942,611 B), deb (13,979,736 B). Checked anonymously:
      every asset HTTP 200, the binary says `bitfrost 0.11.0 beta` and lists `--kiosk`.

### Notes for review (kiosk-1)

- The pointer hiding and fullscreen start are verified only by code and tests, not on a real
  monitor (the build VM has none); the crossfade, the badge and the switch on an anomaly are
  verified with `snapshot --kiosk` (llvmpipe).
- The Windows locale path (`GetUserDefaultUILanguage`) is checked by clippy for the Windows
  target and by the LANGID mapping test only.
- `--lang` does not write `settings.toml` by itself (no flag does); a language given with it
  is saved when Settings next saves.
- The rotation acts on the first panel; other panels of a multi-panel layout keep their
  scenes.

## v0.10.0 – first public release – done

- [x] Hygiene: gitleaks on the tree and the history (clean); no address, MAC, host name or path
      from the author's networks or machines (all test data is synthetic: documentation ranges,
      RFC 1918 examples, the demo generators' own MACs); Czech only in `cs.ftl` (test strings
      and two words in this file translated, the `ui.rs` Czech test now compares with `cs.ftl`);
      no untracked or ignored files besides `target/`.
- [x] Version 0.10.0 (window title and `--version` keep "beta"), CHANGELOG entry, README install
      links to the v0.10.0 assets.
- [x] Release workflow: a tag with "-" is a pre-release, any other tag a normal release marked
      latest. CI no longer downloads the rc2 zip (the rc releases are gone).
- [x] Archive: private `MrRolid/Bitfrost-archive` with the full history (`git push --mirror`:
      42 commits, master and 22 tags, every ref identical to the original).
- [x] History squashed into one commit (b4779a1); all 22 releases and all tags deleted. GitHub
      kept the force-pushed commits reachable by SHA, so the repository was deleted and
      recreated with the single commit (old SHAs now return 422). gitleaks on the new history:
      clean.
- [x] Public since 2026-12-06: description, topics, issues on, wiki and projects off.
- [x] Release run 47654613310 (tag v0.10.0): normal release "Bitfrost 0.10.0", latest, notes
      from CHANGELOG – linux-x86_64 (28,142,872 B), windows-x86_64.zip (33,365,057 B), AppImage
      (17,492,472 B), rpm (14,829,939 B), deb (13,875,020 B).
- [x] Checked anonymously (curl without a token): repo page, all seven README images, release
      page, `releases/latest` → v0.10.0, every asset and every README download link (HTTP 200);
      the binary says `bitfrost 0.10.0 beta`.
- [x] CI 47654587419 (master) and 47654613226 (tag) on b4779a1: rustfmt, clippy + tests (Linux),
      check (Windows), smoke test (Windows, no GPU), cargo-deny – all success.

## rc9 – Yggdrasil black screen, direct on-link edges, Watcher warm-up – done (v0.10.0-rc9)

### 1. Yggdrasil black on live traffic

- [x] Cause: the tree is the only scene fed by DNS messages alone; every switch to it (key 6)
      created an empty tree, and an empty tree drew nothing, not even the root (`build` and
      `labels` returned early). On a live machine answers are cached by the OS and browsers
      and often travel as DoH / DoT, so new plain questions are rare and the panel stayed
      black. Reproduced with a replay of a capture without plain DNS (the guard in 2 fails on
      the rc8 code in all nine sparse Yggdrasil panels and nowhere else). Checked and not the
      cause: the rc5 framing (it never got a box from an empty tree; framing tests below), the
      display scale (the guard runs at scale 2 too), the conditional snaplen (UDP 53 is kept
      long). Not verified on a real live network here (no capture rights in the build VM).
- [x] Fix: each panel keeps the DNS messages of the last 5 min (`Panel::dns_hist`, at most
      4096, cleared on a new source) and a new tree is grown from them; the root is always
      drawn and framed; with no plain DNS for 60 s (`QUIET_S`) the root's label says
      "no plain DNS seen in the last 60 s" / "DNS over HTTPS / TLS is encrypted and cannot be
      shown" and, when any, "encrypted DNS flows (DoH / DoT): n" – DoT by port 853, DoH by
      the SNI of 22 public resolvers (`yggdrasil::DOH_HOSTS`, subdomains too), counted while
      the flows carry packets. New ids `yg-no-plain`, `yg-encrypted-note`, `yg-encrypted`;
      `legend-yg-root-body` extended (all six languages, REVIEW.md).

### 2. Regression guard for all scenes

- [x] `bitfrost-view/tests/scenes.rs`: scenes 1–8 in 1x1 and 2x2 (and 2x2 at display scale 2),
      from the demo and from a nearly empty looped replay (ARP, one HTTPS and one DoT flow,
      no plain DNS); traffic first, then each scene switched to in every panel as a user
      does; a panel with fewer than 20 lit pixels (HUD off, past the scene toast) or a
      non-finite camera fails. `Viewer::panel_frames` exposes the rectangles and cameras.
- [x] `camera::framing_degenerate_content_stays_finite_and_in_view`: one node, two nodes on
      top of each other (with and without label room), nodes 2·10⁴ apart, a NaN position,
      aspect 0 – for the Yggdrasil, Topology and Flocks cameras: finite matrix, every node
      in view and inside the depth range.

### 3. Topology: direct edges on the link

- [x] `netmodel::same_link` (both on-link and in one on-link subnet, or both named by ARP;
      before the subnets are known: both local in one /24 or /64). An edge between two hosts
      on one link is never drawn via the gateway, even when its frames pass the router's MAC;
      off-link traffic through the gateway's MAC still is. Test: host and mirror mode,
      this host ↔ NAS and this host ↔ workstation through the router's MAC direct, this host
      ↔ the routed SSH and web servers and the Internet via the gateway (fails without it).

### 4. Watcher warm-up

- [x] `NetModel::link_known`: a live interface's prefixes or `--local-net` at once; inferred
      networks only after the first 30 s window of source time (early on, the router's MAC
      had carried only the routed SSH server's address and looked like a host – the first
      attempt without the window still paired them). `--local-net` now sets the on-link
      networks on a host-mode replay too.
- [x] `Watch::set_link_known`: while not known, an IP packet's source address is not judged –
      no new-device candidate from it, a known device due to return is not marked seen (the
      first judged packet decides; ARP counts at once), foreign DNS starts no incident; MACs
      are still learned in the learning period, resolvers still trusted.
- [x] Tests (`bitfrost_probe::routed`): mirror mode and a replay without a learning period – no
      new device or return names a routed address, the router and this host are still new
      devices (this host with its address), a remembered router returns with the gateway's
      address (fails without the warm-up); `--local-net` ends the warm-up at once.

### 5. Docs

- [x] CHANGELOG (rc9), README (Yggdrasil caption and history, direct on-link edges, warm-up),
      `.ftl` × 6, REVIEW.md.

### CI and release

- [x] Local: `cargo fmt`, clippy `-D warnings` (Linux and `x86_64-pc-windows-gnu`), `cargo test
      --workspace` 394 passed (the scene guard ~8 min in a debug build on llvmpipe).
- [x] CI run 47648054654 on 3252293: rustfmt, clippy + tests (Linux), check (Windows), smoke test
      (Windows, no GPU), cargo-deny – all success.
- [x] Release run 47649542496 (tag v0.10.0-rc9): private pre-release "Bitfrost 0.10.0-rc9" with
      linux-x86_64 (28,142,872 B), windows-x86_64.zip (33,365,105 B), AppImage (17,492,472 B),
      rpm (14,829,866 B), deb (13,873,832 B). Repository still private.

## rc8 – gateway and routed hosts in host mode – done (v0.10.0-rc8)

Live test of rc6/rc7 in host mode: this host was right, but the Topology gateway was labelled
with the address of a host on another private subnet behind the router (a long SSH session)
instead of the routing table's gateway, and that host vanished from the map. Its packets carry
the router's MAC; the MAC-keyed identity merged it into the gateway.

### 1. MAC and address are paired only for on-link hosts

- [x] `netmodel`: on-link networks (`LocalNets::on_link`, `is_on_link`, thread-local
      `netmodel::on_link` for the viewer). Live capture: the interface's prefixes
      (`sysinfo::local_prefixes`, getifaddrs netmask; `LocalIdentity::nets`; Windows diag:
      `OnLinkPrefixLength`), passed with the default-route gateways through
      `Classifier::set_iface_nets`. Without them: `--local-net` in mirror mode, else ARP, the
      DHCP lease subnet and the /24 (IPv6 /64) of every address that is the only one its MAC
      sends from, unless the MAC is a router (off-subnet traffic, a given or DHCP gateway, ARP
      bound to another address). Until anything is known (first second of a replay) every
      local address counts, as before; the viewer checks the pairing again on every lookup,
      so an early pairing is undone.
- [x] Viewer: `HostDir` (MAC by address, names by MAC), the Topology map (node MACs, culprits)
      and the info card's LAN device pair only on-link addresses. Routed hosts keep their
      address as their identity in every scene.

### 2. The gateway's label

- [x] Host mode: the routing table's gateway address (`ThisHost::gateways`) with the MAC that
      ARP binds to it (`Gateway::route` in the snapshot), else the MAC carrying the traffic
      out. Mirror mode / a replay: the inferred gateway, whose address is now an on-link
      address of its MAC (`NetModel::own_addr`), never a routed host's. The label: "gateway",
      its own node's name and address, then its MAC (with vendor or the user's name).

### 3. Routed private subnets on the map

- [x] Subnets whose hosts are all off the link are rings of their own after the on-link ones,
      labelled "<subnet> · behind the gateway · n hosts" (`topo-subnet-behind`). Elsewhere
      (Planetarium, Flocks, info cards) they are ordinary LAN hosts, no longer named after the
      router's vendor.

### 4. Watcher

- [x] ArpSpoof was already ARP-only. New: `Watch::set_src_on_link` (set by the classifier per
      packet) – the address of a new device, a returning device and the device MAC of foreign
      DNS come only from ARP or on-link traffic. NewDevice / Return stay keyed by MAC.

### 5. Tests

- [x] `bitfrost_probe::routed`: on-link subnet 172.16.10.0/24 (host, NAS, workstation, router
      .254), routed 172.16.20.0/24 (SSH server with a busy session, a web server), Internet
      peers from RFC 5737, MACs from the RFC 7042 documentation block. A private subnet cannot
      be a documentation range, so the LANs are RFC 1918 ranges unlike the reported setup.
- [x] Probe: host mode (route gateway with address and MAC, the routed hosts LAN but off the
      link, no ArpSpoof, no NewDevice); mirror mode (inferred gateway with its own address,
      on-link subnet inferred, routed not); without a learning period the router's MAC is a
      new device never paired with a routed address (fails with the on-link check removed).
- [x] Topology (host and mirror mode, fed as the viewer does): gateway MAC and address, the
      label holds 172.16.10.254 and the router's MAC and no 172.16.20.x, the routed hosts are
      LAN nodes off the hub without a MAC, `HostDir` gives them no MAC or vendor name, the
      routed subnet is a group behind the gateway, the on-link NAS keeps its MAC.
- [x] The rc6 / rc7 tests pass unchanged.

### 6. Docs

- [x] CHANGELOG (rc8), README (Topology map, mirror-port on-link networks), legend texts for
      the gateway and subnets and the new label in all six `.ftl` files, REVIEW.md.

### CI and release

- [x] Local: clippy `-D warnings` (Linux and x86_64-pc-windows-gnu), rustfmt, all 387 tests
      green (truth tests 14 min on llvmpipe).
- [x] Visual check (release build, replay of the routed fixture, Topology): host mode – hub
      "gateway · 172.16.10.254 · 00:00:5e:00:53:fe", the SSH and web servers in their own
      ring "172.16.20.0/24 · behind the gateway · 2 hosts", this host 172.16.10.5; mirror
      mode – "gateway · inferred" with the same address and MAC, no this host.
- [x] CI on d582bea green (clippy + tests Linux, Windows check, Windows smoke test without a
      GPU, rustfmt, cargo-deny); release workflow for v0.10.0-rc8 green; private pre-release
      "Bitfrost 0.10.0-rc8" with all five packages (Linux binary 28.1 MB, Windows zip
      33.4 MB, AppImage 17.5 MB, rpm 14.8 MB, deb 13.9 MB); repository still private.

## Known limitations / notes for review

- M3: on llvmpipe a 2x2 layout at 1280×720 takes ~0.4 s per frame in the debug build; every
  panel has its own post-processing chain. Real GPUs await testing.
- M3: the HUD (counters, ticker, anomaly panel) stays window-wide and covers the corners of the
  edge panels (HUD boxes no longer cover each other or the panel titles since M3b-1).
- M3: the waterfall's lanes are as wide as one log bin; with 15 lanes the lane labels at the
  axis are thinned out so they do not overlap.
- M3: picking needs an object within 7 px of the click; thin waterfall lines are easier to hit
  at their peaks.
- M3: the window (keys, mouse, hot reload) is verified only through snapshots and tests,
  not on a real monitor.

- M3c: ja, zh-CN, de and es are machine translations awaiting native review (ids per release
  in `assets/i18n/REVIEW.md`); the legend texts are long, at small
  window sizes the legend font shrinks (minimum ~7 px) and may get hard to read.
- M3c: the legend shape samples use the scene shaders but are drawn into the output target
  without the bloom / tonemapping of the scene pass, so they look slightly flatter.
- M3c: promo keeps public domains by default (`promo_domains = "keep"`); a public-looking
  name that is in fact internal (e.g. `intranet.example.test`) is therefore shown – set
  `promo_domains = "fake"` for such networks.
- M3c: the disk was full during the build (148 GB, 2 MB free); I deleted only `target/debug`
  (rebuildable) and built without debug info.
- The window is verified only under Xvfb with llvmpipe (screenshot via `import`); keys and fullscreen
  on a real monitor await review.
- I did not run `run` on a real interface due to missing sudo; the same code is verified
  in a user namespace on `lo`.
- Anomaly detection: port scan and new device since Demo-home; the rest is M9.
- PACKET_FANOUT (multiple capture threads) and a second full-snaplen socket for reconstruction are not
  there yet – one thread is enough for office traffic.
- Benchmarks via `criterion` (SPEC 10) are not there yet; `bitfrost bench` does the measuring.
- On llvmpipe a 1080p frame takes ~180–260 ms GPU; the `lite` profile (5.6) comes only in M8.
- Visual tuning (rain density, bloom/trails strength, shape speed) awaits feedback.
- M5: the binary with sound is dynamically linked against `libasound.so.2` (every desktop distribution
  has it; on a server without it only the `--no-default-features` build starts). `libasound` is LGPL,
  linked dynamically as a system library; the core (`bitfrost-core`) does not depend on it.
- M5: the build VM lacks `libasound2-dev`; I installed nothing – building with a local
  pkg-config shim outside the repository (`alsa.pc` + symlink `libasound.so` → system
  `libasound.so.2`, `PKG_CONFIG_PATH`). None of it is in the repo.
- M5: at startup without a device, ALSA prints a few lines "ALSA lib … Unknown PCM default" to stderr
  (libasound prints them itself, cpal cannot suppress them); otherwise it affects nothing.
- M5: I could not do an actual listening test (the build VM has no sound) – verified only by measuring the WAV
  and a spectrogram; tuning of volumes and note density awaits listening.
- M5: the cricket is not heard in the normal demo (it never goes quiet); it is audible with `--traffic 0` or `--empty`.
- M3a: traceability (SCENES 0.1/11, click on an object → info card) comes with M3; the camera rule
  does not apply to rain (it has no camera).
- M3a: `shown 1:N` applies to shapes; drops need no sampling – a flow's drop carries all its
  packets since the last drop (trail length), nothing is discarded.
- M5: the earcon reacts to the ANOM string and the ANOMALY flag (detector output in both demo
  profiles since M3b-2).
- M2: new core dependencies (RustCrypto `aes`, `aes-gcm`, `hkdf`, `sha2`) are MIT/Apache-2.0;
  transitively `subtle` was added under BSD-3-Clause (permissive, not GPL) – for review.
- M2: ECH – real and GREASE ECH cannot be distinguished passively; the outer SNI + "ECH" is shown.
- M2: labels are in the HUD text layer; since Demo-home they are placed off the HUD boxes.
- M2: a TLS ClientHello split across more than ~2,6 kB (third segment) is reassembled only if
  the third segment is also shorter than 1200 B; otherwise what was in the first two is shown (the SNI is usually
  at the end after the key share, so it is then missing). Today's browsers send 1,5–2 kB.
- M2: QUIC – only the client side is decrypted (ServerHello in QUIC is always TLS 1.3).
- M2: SMB/NFS files are captured only for sessions whose CREATE/LOOKUP happened during capture.

## Currently working on

Nothing – v0.12.0-rc1 released as a pre-release.
