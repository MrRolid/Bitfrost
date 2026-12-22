# Changelog

Bitfrost is a beta until 1.0. 0.10.0 is the first public release; the
earlier versions were private pre-releases. Versions before 0.6.0 were named
after milestones only.

## v0.12.0-rc1 – 2026-12-22 – unencrypted logins and DNS tunnels

### Added
- **Unencrypted login**: a warning when a password is sent without encryption
  (HTTP Basic, FTP, POP3, IMAP, SMTP, Telnet). One line per client, server
  and protocol, then a counter. After STARTTLS there is no alert. Bitfrost
  notes only that a password was sent: never the password or the user name,
  not even a hash or the length.
- **Suspected DNS tunnel**: a warning when one client's plain DNS questions
  under one domain look like smuggled data. At least three of four signals
  must agree (different names, encoded-looking names, TXT / NULL / CNAME
  share, bytes carried). DNS over HTTPS and DNS over TLS are not covered.
  New `[watch]` keys: `dns_tunnel_names`, `dns_tunnel_bytes`,
  `dns_tunnel_ignore`.
- **Settings → Detectors**: every detector on or off, effective at once.
- Yggdrasil shows a suspected tunnel as a red branch with the domain and the
  client; in kiosk mode it is the scene for it. Unencrypted logins go to the
  topology map.
- The office demo stages one of each as real packets; the home demo is
  unchanged.

### Changed
- Live capture keeps 4096 bytes (instead of 512) also of HTTP requests with
  the methods PROPFIND, PROPPATCH, DELETE, OPTIONS, PATCH and REPORT, whose
  `Authorization` header may come late.
- URLs in the ticker never show `user:password@`.

### Fixed
- `bitfrost watch --replay` could lose anomalies on a fast machine (the file
  was read faster than the lines were printed) and the last counters at the
  end of a file.
- Payload bytes of a plain login (rain glyphs, the trigram cube) were shown
  like any other text; such packets now carry no payload sample.

## v0.11.0 – 2026-12-21 – kiosk mode

A normal release (0.11.0-rc1 and rc2 plus three fixes). New for users:

- **Kiosk mode** for a lobby, kitchen or lab screen: `bitfrost --kiosk` (also
  with `demo`, `run`, `replay`) or Settings → start mode "kiosk".
  Fullscreen without the menu, the pointer hidden after 3 s; `F10` / `Esc`
  open the menu. The scenes take turns, driven by the data and never at
  random: a new anomaly brings up the scene that shows its source, a scene
  with nothing to show is skipped, and without traffic nothing switches. The
  HUD badge says what is on screen and why.
- **Director camera**: in the 3D scenes the camera glides to the source of
  the current anomaly, a new device or the busiest flow, else it rests on
  the overview.
- **Quiet hours** (22:00–07:00 local time by default): the picture dims and
  the sound is muted; an anomaly brings full brightness back while it shows.
- **Burn-in protection**: the HUD moves by a few pixels every 3 minutes and
  boxes that do not change for 10 minutes dim.
- **Language from the system** at the first start, when it is one of the six
  languages; `--lang`, the config, Settings and `F2` win.
- All of it is in Settings → Kiosk mode and `[kiosk]` in the config; see
  "Lobby screen" in the README, with an autostart example.

### Fixed (since rc2)
- When a HUD box appeared, grew or moved (the anomaly box, an info card, the
  kiosk badge), a scene label could cover it for one frame. Labels are now
  placed after the HUD of the same frame is laid out, and the tests check
  every box in every frame.
- Starting in fullscreen (`--kiosk`, `--fullscreen`) on X11 showed a normal,
  decorated window until the first slow frame was drawn – a short flash on a
  GPU, seconds on a software renderer. Drawing now waits until the window is
  on screen and fullscreen is requested.
- The event log showed anomalies with the raw text "tag-ANOM" instead of
  their tag.

## v0.11.0-rc2 – 2026-12-19 – kiosk mode (part 2)

### Added
- **Director camera** in kiosk mode for the 3D scenes (planetarium,
  topology map, Yggdrasil, flocks, trigram cube): the camera moves only
  toward real things – the source of the current anomaly (its culprit from
  the Watcher note, or for floods the flow with the most marked packets),
  a new device, or the busiest flow of the last 10 s when it carries at
  least a quarter of the bytes – and otherwise rests still on the overview.
  Slow glides, every subject held at least 12 s (an anomaly's source 20 s),
  a busier flow takes over only with 1.5× the bytes. The kiosk badge says
  what it follows ("following: Port scan source", "following: busiest
  flow", "overview"); a subject the scene does not draw leaves it on the
  overview. `[kiosk] director_camera` (default on).
- **Quiet hours**: `[kiosk] quiet_hours` (default "22:00-07:00", local
  time; "" turns them off) and `quiet_brightness` (default 0.3): the whole
  picture – scenes, labels, HUD – dims and the sound is muted (the user's
  on/off stays). An anomaly still shows and lifts the brightness to normal
  for its hold, then dims again. The badge adds "quiet hours".
- **Burn-in protection** in kiosk mode: the whole HUD shifts by a few
  pixels every 3 minutes along a slow ring of nine offsets (no shift first),
  and HUD boxes whose text has not changed for 10 minutes dim to 70 % until
  they change. Documented in the legend as screen care, not data. Scene
  labels avoid the boxes where this frame's shift puts them.
- **Settings → Kiosk mode** in the menu: the scenes in the rotation, time
  per scene, anomaly hold, director camera, quiet hours from / until (half
  hours), quiet brightness. A running kiosk takes changes at once; they are
  saved to `settings.toml` (a `[kiosk]` table) only once changed there.
- `snapshot --local-time HH:MM` renders kiosk quiet hours deterministically;
  `snapshot --menu kiosk`.
- Legend entries for the director camera, quiet hours and burn-in
  protection; a new help line.
- Tests: the camera's subject sequence for the first five minutes of the
  office demo through the real generator and detectors, its hold times, a
  silent demo that never moves the camera; the camera's glide; quiet hours
  with a fake clock (parsing over midnight, dimming, the anomaly lift, the
  morning) and through the real viewer (snapshot brightness at 23:00 vs
  noon); burn-in offsets and dimming; HUD boxes at every shift offset with
  the longest kiosk badge in three languages; scene labels against the HUD
  at DPI 1.0, 1.5 and 2.0 with the HUD shifting every frame; the Kiosk page
  steps; `[kiosk]` keys and the `settings.toml` round trip.

### Changed
- The HUD badge row wraps onto more lines (right-aligned) when it is wider
  than the window, instead of reaching past its left edge.

## v0.11.0-rc1 – 2026-12-15 – system language, kiosk mode (part 1)

### Added
- **Language from the system**: at the first start the UI follows
  `LC_ALL`, `LC_MESSAGES` or `LANG` (Linux, the first one set) or the
  user's display language (Windows) when it is one of the six languages,
  else English. `--lang`, `[general] language`, Settings and `F2` win; the
  Settings page now saves the language only when it was chosen, so one
  taken from the system follows it when it changes.
- **Kiosk mode** for a lobby or kitchen screen: `bitfrost --kiosk` (also
  with `demo`, `run`, `replay`) or Settings → start mode "kiosk". Fullscreen
  without the menu, live capture on the default-route interface (the demo,
  marked DEMO, where capture cannot start), the pointer hidden a few
  seconds after it stops moving, the "? = help  L = legend" hint kept,
  `F10` / `Esc` open the menu. Privacy is office unless set explicitly.
- **Scene rotation in kiosk mode**, driven by data and never random: a
  playlist (rain, planetarium, topology map, Yggdrasil, flocks) with a dwell
  time of 90 s; a scene with nothing to show (Yggdrasil without plain DNS)
  is skipped while empty. A new anomaly (warning or alert) switches at once
  to the scene that shows its source – port scans to the planetarium, SYN
  floods and RST storms to the flocks, LAN device anomalies to the topology
  map – and holds it at least 60 s; an anomaly for another scene waits for
  the hold, one for the same scene only relabels it. Without traffic
  nothing switches. Switches are a 0.8 s crossfade from the old scene's
  last frame; the HUD badge says "KIOSK · scene · rotation" or "KIOSK ·
  scene · anomaly: Port scan". `[kiosk]` in the config: `playlist`,
  `dwell`, `anomaly_hold`.
- `packaging/bitfrost-kiosk.desktop`: an autostart example
  (`~/.config/autostart`) and a "Lobby screen" section in the README.
- Tests: locale names and precedence with fake environment values and
  Windows language ids; the rotation rules; the exact scene sequence of the
  first ten minutes of the office and the home demo through the real
  generators and detectors; no switch without traffic; `[kiosk]` parsing.

## v0.10.0 – 2026-12-06 – first public release

The first public release. It is the v0.10.0-rc9 code, tested on real
hardware (Linux Mint with an NVIDIA GTX 1050 Ti in host mode with routed
subnets and direct on-link transfers, a Windows virtual machine without a
GPU, a Panasonic Toughpad with Intel HD Graphics 520), and contains
everything listed under rc1–rc9 below:

- **Scenes**: rain, waterfall, trigram cube, planetarium, collision detector,
  Yggdrasil (DNS tree), flocks and the topology map, in 1, 2 or 4 panels.
- **Truthful by design**: every shape, colour and sound comes from real
  packets; the demos build real Ethernet frames that go through the same
  classifier and detectors as a live capture.
- **The Watcher**: passive LAN anomaly detectors (new and returning devices,
  ARP spoofing, rogue DHCP and IPv6 routers, foreign DNS, port scans and
  more) with evidence, in the window or headless with `bitfrost watch`.
- **Capture modes**: this host or a mirror port (observer), routed private
  subnets, on-link networks from the system or `--local-net`.
- **Sound** with four schemes, a launcher menu, quality presets, privacy and
  promo modes, six languages (English and Czech by hand; German, Spanish,
  Japanese and Simplified Chinese machine-translated, awaiting review).
- **Packages**: Linux binary, .deb, .rpm and AppImage; a Windows zip (demo
  and pcap replay; live capture is Linux only).

### Changed
- Test data and docs contain only synthetic, documentation and private
  example addresses.

## v0.10.0 (rc9) – Yggdrasil black screen, direct on-link edges, Watcher warm-up

### Fixed
- **Yggdrasil (key 6) was a black panel on live traffic.** Cause: the tree
  is the only scene that grows from DNS messages alone, every switch to it
  started an empty tree, and an empty tree drew nothing – not even its root.
  On a live machine the operating system and the browsers cache answers and
  often use DNS over HTTPS / TLS, so new plain questions are rare and the
  panel stayed black (reproduced with a capture that carries no plain DNS;
  the guard below fails on it in every panel). (The rc5 camera framing, HiDPI and the snaplen filter
  were checked and are not the cause: the framing never received a box from
  an empty tree, and the new framing tests show it stays finite with one
  node, two nodes on top of each other and nodes far apart.) Now every panel
  keeps the DNS messages of the last five minutes and the tree opens with
  them; the root is always drawn and framed; with no plain DNS for a minute
  it says "no plain DNS seen in the last 60 s – DNS over HTTPS / TLS is
  encrypted and cannot be shown" and counts the encrypted DNS flows (DoT on
  port 853, DoH by the server name of well-known public resolvers).
- **Topology map edges**: traffic between two on-link hosts (the capture
  interface's own subnet, or the same inferred local subnet in mirror mode)
  is a direct edge, even when its frames pass the router's MAC (proxy ARP,
  client isolation). Only traffic leaving the subnet runs via the gateway.
- **Watcher warm-up** (the rc8 weakness): on a mirror port and in a replay
  the on-link networks are trusted only after the first 30-second window.
  Until then new devices, returns and foreign DNS do not judge the address
  of an IP packet: no candidate is taken from it, a known device's return
  waits for the first judged packet (ARP counts at once), MACs are still
  learned in the learning period. `--local-net` (now also on a replay in
  host mode) and a live interface's prefixes make the networks known at
  once.

### Added
- Regression guard for every scene: all eight scenes in one panel and in a
  2x2 grid (also at display scale 2), from the demo and from a nearly empty
  replay without plain DNS; a completely black panel or a camera with NaN /
  infinity fails. It fails on the rc8 Yggdrasil in every sparse panel.
- Tests: framing of degenerate content, the tree's caption and the DoH /
  DoT detection, an on-link pair (also through the router's MAC) as a
  direct edge and routed pairs via the gateway in host and mirror mode, the
  Watcher warm-up in mirror mode and a replay (no new device or return
  names a routed address; devices are still found).

## v0.10.0 (rc8) – gateway and routed hosts in host mode

### Fixed
- **A host behind the router no longer merges into the gateway.** Packets
  from a private subnet reached through the router (here: a long SSH
  session to another private /24) carry the router's MAC; the MAC-keyed
  identity paired that host's address with the router, so the Topology
  gateway was labelled with the remote host's address and the remote host
  vanished from the map. MAC and address are now paired only for on-link
  hosts – addresses inside the capture interface's own subnets (its
  prefixes from the system; in mirror mode the configured or inferred local
  networks). Everything reached through a router is identified by address.
- **The gateway** on the Topology map is labelled with the routing table's
  gateway address (mirror mode: the inferred one) and its own MAC (from the
  ARP binding), never with the address of a host behind it. The inferred
  gateway's address in mirror mode is likewise an on-link address of its
  MAC.
- **The Watcher** binds MACs to addresses only from ARP and on-link
  traffic: a new device, a returning device and foreign DNS never name a
  routed address as the router MAC's; ARP spoofing was already ARP-only.

### Added
- Private subnets seen behind the gateway are separate LAN groups "behind
  the gateway" on the Topology map and ordinary hosts in every other scene
  (Planetarium, Flocks, info cards, which no longer name them after the
  router's vendor).
- On-link networks: the capture interface's prefixes (getifaddrs netmask on
  Linux, the on-link prefix length on Windows) and its default-route
  gateways go to the capture; without them (mirror mode, a replay) they are
  `--local-net` in mirror mode, else ARP, the DHCP lease subnet and the /24
  (IPv6 /64) of every address that is the only one its MAC sends from,
  unless that MAC is a router.
- Tests with a routed-subnet fixture (an on-link host, a routed private
  subnet, a busy SSH session to a routed host) in host and mirror mode: the
  gateway's label, the routed host as its own node in the group behind the
  gateway, no ARP-spoof alert, no new device paired with a routed address.

## v0.10.0 (rc7) – mirror port (observer) mode

### Added
- **Capture mode** `auto` (default), `host`, `mirror` (`--mode`,
  `[capture] mode`). `auto` switches to mirror mode when the capture
  interface has no address, or when less than 2 % (`[capture]
  mirror_share`) of the packets of a 30-second window involve its own
  addresses – a switch mirror / SPAN port that only sees other hosts. Every
  following window is evaluated again. A replay counts as a host capture
  when one address is on at least 80 % of the unicast packets. The HUD, the
  key help and `bitfrost diag` show the mode and why it was chosen.
- **Mirror mode has no "this host"**: nothing is invented. The centre of the
  Planetarium and the hub of the Topology map is the gateway inferred from
  traffic – the MAC behind which the most distinct off-subnet addresses are
  reached, confirmed by the DHCP router option and its ARP binding; several
  gateways are allowed (further ones are labelled where they stand). It is
  marked "inferred" and the info card lists the evidence. Without a gateway
  the Planetarium centre is a neutral "observed network" and says so.
  `--gateway <IP or MAC>` / `[capture] gateway` override it.
- **Local networks**: private ranges, every address an ARP packet names and
  the subnet of a DHCP lease, or exactly `--local-net <CIDR>` (repeatable) /
  `[capture] local_nets`. Inside is LAN, outside Internet in every scene,
  the sound's stereo side, the info card and the Watcher.
- RTT in mirror mode is measured between the observed pairs and labelled so;
  the Watcher, new-device and return notices and the known-devices memory
  work per observed MAC.
- Tests with mirror fixtures: the capture host never appears, a quiet
  management address (1 % vs 5 %, configurable threshold), two gateways, no
  gateway, `--gateway` (address and MAC) and `--local-net` overrides,
  re-evaluation when the traffic changes, replays, and the viewer side
  (centre label, Topology hub, LAN / Internet by the local networks).

### Fixed
- The fonts are embedded once: `FONT_BYTES` and `SC_FONT_BYTES` are
  `static` instead of `const`, so the Windows exe no longer carries the
  Noto Sans SC font twice.

### Changed
- rc6 inferred "this host" on a mirror port; mirror mode replaces that.
- README: "Mirror port" section (switch setup in general terms, what is
  inferred, overrides); man page, example config, six languages (20 new
  texts, 3 changed legend texts).

## v0.10.0 (rc6) – this host from the system, menu first

### Fixed
- **This host** on a live capture comes from the operating system, not
  from traffic heuristics: every IPv4 and IPv6 address of the capture
  interface (getifaddrs) and the gateway of its default route (the kernel
  routing table, IPv4 and IPv6). If the interface has several addresses,
  all of them are this host; a busier machine on the same network is no
  longer shown as this host. The addresses appear on the Planetarium star,
  as "this host" on the Topology map (whose gateway now comes from the
  routing table), in the info card of a flow of this host (with the
  gateway) and in `bitfrost diag` (GetAdaptersAddresses on Windows). A pcap
  replay, the demo and a mirror port (where the interface's own addresses
  never appear) infer it from the flows and label it "inferred from
  traffic". Tests with fake interface data, including a host that talks
  far more than this one.
- **Launcher menu first**: the desktop entry ran `bitfrost demo` and the
  AppImage added `demo` when started without arguments, so the menu only
  appeared after Esc. Both now start plain `bitfrost`; without a mode the
  menu is always the first frame, over the dimmed background, unless
  Settings → start mode says to start directly (a fresh install shows the
  menu). Tests for the start decision and for the first frame.

### Changed
- README and the Windows zip's README: the Windows builds are provided as
  is, built and smoke-tested in CI only, not tested by the author on real
  hardware; Linux is the primary platform; feedback via GitHub issues is
  welcome.
- Six languages: 4 new texts (this host, inferred, card rows).

## v0.10.0 (rc5) – launcher menu, sound schemes, quality presets, hardware fixes

### Added
- **Launcher menu**: `bitfrost` without a command (a double click on
  Windows) opens it; `F10` or `Esc` opens it again (`Esc` first closes an
  open card; `Q` still quits). Start the demo (home / office), live capture
  (interface picker, default route preselected) or a pcap replay;
  **Settings** (language, privacy, sound scheme and volume, quality preset,
  default layout, start mode: menu / demo / live directly next time; saved
  to `settings.toml`); **Devices** (the known devices of earlier live runs:
  MAC, vendor, randomized flag, name, first / last seen; editable name, a
  per-device return alert switch and a "known" switch, saved to the
  known-devices state file); **About** (what Bitfrost does and does not do,
  measured hardware, the project page, a Bitcoin donation QR code with the
  address as copyable text). The running mode stays behind the menu, dimmed
  and blurred (rendered at a fraction of its size). Keyboard and mouse; six
  languages; `snapshot --menu PAGE`.
- **Sound schemes**: Ambient (improved default), Retro terminal (short beeps
  and clicks), Minimal (only anomalies and returns), Off – Settings,
  `--sound-scheme`, `[audio] scheme`. Render and silence tests per scheme.
- **Quality presets** Low / Medium / High / Ultra: chosen from the GPU time
  measured at start, one step down when the frame rate stays below 30 fps
  for 5 s (HUD badge and toast), fixed in Settings, `--quality`,
  `[view] quality`. Higher presets show more of the real data (sampling
  budgets ×0.4 / 0.7 / 1 / 1.6, trigram history 4 / 6 / 8 / 12 s) and render
  sharper (render scale 0.5 / 0.75 / 1 / 1.5 supersampling, bloom from
  Medium).
- **Automatic framing** of the trigram cube, Yggdrasil, flocks and the
  topology map: the camera fits the content's bounding box into the panel,
  glides only when the box changes and then stops.
- **Fictional demo providers** for the documentation ranges (RFC 5398 AS
  numbers 64500–64510, invented cloud, CDN and ISP names), demo only, marked
  "demo data" in the legend and the info card, so the topology map can show
  provider groups; real captures use only the real ASN snapshot. The info
  card shows the provider of an Internet host.
- Recommended hardware with measured numbers in the README and About.

### Changed
- **Ambient sound**: the chord follows the traffic phase (quiet, calm,
  normal, busy) and the mix of the two strongest classes and changes on a bar
  line (about 12 chord changes a minute instead of 2 in the busy demo);
  throughput opens the pad's filter instead of only raising the volume;
  stereo from the origin (LAN left, Internet right, multicast centre);
  more melodic notes from new flows, flow ends and names.
- **Topology map layout**: the Internet groups are packed in columns beside
  the LAN instead of a tall arc, the multicast and switch rows sit right
  above and below the LAN, group labels are attached to their group, and
  every edge ends at a drawn node (no dangling multicast lines).
- Known-devices file: an optional seventh column with the flags
  `no-return` and `not-known` (older files load unchanged).
- `Esc` with nothing open opens the menu instead of quitting.

### Fixed
- **Horizontal cyan streaks across the trigram cube at 13 fps** (Intel HD
  Graphics 520, DX12): the point quad's corners came from a dynamically
  indexed local array, which this driver path turned into garbage corners
  (and scratch memory); they are now computed from bit masks. The cube draws
  only the ring range younger than its fade time instead of all 131,072
  slots, points behind the eye are skipped, and the swept streaks of the
  planetarium and the flocks are capped per frame. A GPU test renders the
  cube for 90 frames and fails on any lit pixel outside its projected box.
- **Waterfall showed only the newest row** after switching scenes: each
  panel now keeps the 60 s history in the background, so the whole floor is
  filled when the waterfall comes back; a finished row keeps the events of
  its last frame.
- **Small content at 1440p** (Yggdrasil, flocks, cube, topology): fixed by
  the automatic framing; trigram points scale with the panel height and the
  display scale factor.

## v0.10.0 (rc4) – topology map, clearer trigram cube, labels by DPI

### Added
- **Topology map** (scene 8): a hologram table of every host the capture has
  seen. The LAN on the left, grouped by subnet (IPv4 /24, IPv6 /64) with the
  gateway – the MAC that carries the Internet traffic – as the hub; the
  Internet on the right, grouped by provider (AS), owner (server-name suffix,
  curated table) or top-level domain, cycled with `O`. Hosts never vanish:
  idle ones dim and show "last seen". Edges are real flows (thickness from
  throughput, colour by class, multicast / broadcast dashed, fading when the
  flow ends). Switches appear only when they announce themselves (LLDP, CDP,
  STP bridge PDUs – new parser in the probe). Anything without data for the
  current key goes to "unknown". The anomaly culprit is red with a pulsing
  ring, a new device has a flashing frame, a returning device an orange ring.
  Click a host or an edge for its info card (`N` names a LAN device). Full
  legend, six languages, deterministic layout.
- **Bundled IP-to-ASN data**: a dated snapshot (2026-12) of DB-IP's IP to ASN
  Lite database, CC BY 4.0 (IP to ASN data: DB-IP.com), compiled in and
  decoded offline; `tools/asn/build.py` refreshes it
  (`assets/asn/README.md`), `bitfrost diag` shows the snapshot.
- **Trigram cube reading aids**: framed regions with captions (ASCII text,
  zero / low bytes, "uniform fog = encrypted or compressed"), points coloured
  by the sampled packet's origin (LAN unicast, multicast / broadcast,
  Internet, unknown), a live caption with numbers ("88 % uniform: mostly
  encrypted · 7 % text"), and `D` for a split view with a LAN and an Internet
  cube side by side.
- **Randomized MACs** (locally administered) are marked "randomized MAC" in
  the info card, labels, anomaly evidence and `bitfrost watch`; a device that
  announces the same DHCP / mDNS host name as a named device shows
  "possibly <name>" (a hint, never merged).
- Office demo: a colleague's laptop comes back from lunch at 140 s (a return
  notice; two hours compressed into two minutes), repeating every 300 s.
  Its flow records now carry MAC addresses like the classifier's.

### Changed
- **Return notices are on by default** (`[watch.return] enabled = true`): a
  known MAC reappearing after an absence is a security-relevant event. The
  GDPR / workplace note is gone from the README, SPEC and legend; the general
  note (capture only on networks you own or may monitor) stays.
- **Label size follows the panel and the display scale factor**: 9–13
  logical px times the scale factor, at most 1/30 of the panel height, at
  least 9 px; window scale-factor changes are followed; `snapshot
  --scale-factor`.

### Fixed
- **Labels twice too large in reduced mode** (rc3 on a GPU-less Windows VM
  at 1280×800): panel text was laid out in panel pixels but drawn in render
  target pixels, so at half render scale every label was doubled.

## v0.10.0 (rc3) – Windows startup, device names, return notices

### Fixed
- **Windows: the program vanished at start** (a GPU-less virtual machine, a
  Panasonic Toughpad FZ-G1 with integrated Intel graphics). `bitfrost.exe`
  was a console program, so a double click without arguments printed the
  usage into a console that closed at once (reproduced in CI with the rc2
  zip). It is now a GUI program that starts the demo without arguments;
  `bitfrost-console.exe` in the zip is the same program for terminals.
- **Never dies silently**: a panic hook and top-level error handling. On
  Windows a message box explains what failed, the likely cause and what to
  try, with the log path. The log is always written:
  `%LOCALAPPDATA%\Bitfrost\bitfrost.log` on Windows, stderr plus
  `~/.local/state/bitfrost/bitfrost.log` on Linux (the previous run's log
  is kept as `bitfrost.old.log`). Covered: no usable adapter, missing
  features or limits, surface creation, missing assets; a sound failure never
  stops the program (it continues muted with a warning).
- **Adapter fallback chain**: DX12, Vulkan, GL, then the DX12 WARP software
  adapter on Windows; Vulkan, GL, then lavapipe on Linux. Every attempt and
  the reason for a rejection goes to the log.
- **Reduced mode**: an adapter below the default limits, or a software
  renderer in a window, starts at the lowest quality (half render scale, no
  bloom, no trails, half the particles); the HUD says "reduced mode: <reason>".
- Assets (fonts, translations, shaders, example config) are embedded; the
  config is also found as `bitfrost.toml` next to the exe, never relative to
  the working directory.

### Added
- `bitfrost diag`: version, OS, log and config paths, every adapter with
  backend, driver, features and limits, which one would be chosen and why,
  the device it opens, sound devices and a check of the built-in assets
  (shaders compiled on the chosen device).
- CI smoke test on `windows-latest` without a GPU (WARP): reproduces the rc2
  start, runs `diag`, renders demo frames to PNG and keeps the GUI build's
  demo window running for 30 s.
- **Device names**: `[devices]` (`"aa:bb:cc:dd:ee:ff" = "Living room TV"`)
  or N in the info card of a LAN device (Enter saves – to the known-devices
  file in live capture, for the session in demo and replay – Esc cancels, an
  empty name removes it). Shown in scene labels, the info card, the anomaly
  box, the event log and `bitfrost watch`. Promo fakes them, stealth hides
  them.
- **Return notices** (`[watch.return]`, off by default): a known device
  silent longer than `absent_after` (default 2 h) gives an orange notice
  "<name> is back after 2 h 14 min". New severity **notice** between info
  and warning: orange ◆ in the anomaly box, the event log and the legend, a
  soft in-scale chime, no glitch. The README explains why it is off by
  default (monitoring of persons, GDPR, workplace rules). The home demo has a
  household phone that comes home at night (the demo waits 5 minutes);
  replay uses capture time.
- Translations for every new text in all six languages (de, es, ja, zh-CN by
  machine, see `assets/i18n/REVIEW.md`).

## v0.10.0 (rc2) – fixes before the public release

### Fixed
- **New device false positive**: a device that stayed silent during the
  learning window (for example a Raspberry Pi that only announces itself
  over mDNS now and then) was reported as new when it spoke later. Live
  capture now remembers every device per interface in
  `~/.local/state/bitfrost/devices-<interface>.tsv` (MAC, first and last
  seen, vendor, last mDNS / DHCP / NetBIOS names) and loads it on start; a
  device seen in any earlier run is never new. The learning time and
  `known_macs` stay configurable; `remember_devices = false` switches the
  file off. Demo and pcap replay keep no state.
- **Flocks predator on the wrong host**: the predator was the side that
  opened the marked flow, so a new device answering a connection this host
  had opened showed this host as the predator. Predators are now the
  incident's culprit from its evidence (the scanner, the new device, the
  ARP poisoner by its MAC, the rogue DHCP server or router, the poisoning
  responder) – the sender of the marked packets. The Planetarium's rogue
  body follows the same rule; rain and the collision detector already
  highlight the marked packet's own flow.
- The info card and the anomaly card are on top of every scene label:
  labels keep out of the card's area (a label that only fits under it is
  left out). Visible before in `docs/img/rain-alert.png`.
- Promo mode: a fake IPv4 address never stays in the real address's /24, so
  it can no longer happen to be a neighbour's real address (a 1-in-256
  chance per address before; caught by a flaky CI run).

### Changed
- `.gitignore` covers every snapshot output (frame sequences, GIF / video
  renders) and the known-devices state files.

### Catalog
- SCENES 4.3 "Topology map" (extends the holographic table): the next scene
  after the public release – persistent hosts on both sides of the gateway,
  grouping by subnet, provider (ASN), owner (DNS / SNI suffix) or TLD, real
  flows as edges, "unknown" instead of guesses.

## v0.10.0 (rc1) – the Watcher, packages, GPL

### Added
- **Watcher**: passive anomaly detectors (SPEC 2.7), each with a documented
  rule and thresholds in `[watch]` of the config, fixed memory and no
  allocation per packet:
  ARP spoofing (gateway takeover is an alert; boot announcements, DHCP
  renumbering after a quiet period and VRRP/HSRP/CARP virtual MACs are not
  reported), rogue DHCP server and changed DHCP options, rogue IPv6 router
  advertisements (unknown router, spoofed router, lifetime-0 tricks, prefix
  and RDNSS changes), LLMNR / NetBIOS / mDNS poisoning, MAC flood, SYN flood,
  RST storm, foreign DNS resolver. Port scan and new device stay; the
  learning time and a list of known MACs are configurable.
- Evidence per anomaly: detector, severity (info / warning / alert), the
  addresses and MACs with their vendor, first and last time, packets,
  occurrences and the matched rule in plain words. Click an anomaly line (or
  the anomaly box) for its info card. Privacy levels and promo mode apply.
- Severity drives the presentation: info = anomaly box only, warning = plus
  earcon, alert = plus glitch of every panel and a larger anomaly box.
  Repeats aggregate into one line with a counter.
- `bitfrost watch`: the Watcher without a window. Anomalies with evidence to
  stdout as they happen, a summary per detector every 10 minutes and on
  exit, `--json` for one JSON object per line. Live capture, `--replay` and
  `--demo`.
- Demo: staged ARP spoofing (a compromised laptop poisons the gateway),
  rogue DHCP (a guest's travel router) and LLMNR poisoning in the home
  timeline, and matching episodes in the office profile. They are packets
  only; the detectors find them on their own.
- Packages: Linux x86_64 binary, `.deb`, `.rpm` and AppImage built by GitHub
  Actions on a version tag. CI on every push (fmt, clippy, tests on
  lavapipe, cargo-deny).
- `snapshot --sequence FROM,EVERY` saves a frame sequence.
- `--version` and the window title show the version with "beta".

### Changed
- Licence: **GPL-3.0-only** (was MIT OR Apache-2.0). Third-party licences in
  `THIRD_PARTY_LICENSES`.
- The glitch is reserved for alerts; a marked packet only flashes.

## v0.9.0-m3b2 – Yggdrasil and Flocks
- Yggdrasil (key 6): the DNS tree grown from real DNS, mDNS and LLMNR.
- Flocks (key 7): one bird per connection, a predator per attacker.
- Office demo anomalies come from the detectors, never from the generator.

## v0.8.1-demo – home demo profile
- A household of about thirty devices built as real frames, a ten-minute
  staged timeline, the port-scan and new-device detectors, calmer sound,
  one label style.

## v0.8.0-m3b1 – Planetarium and Collision detector
- Passive RTT in the probe (TCP, DNS, ICMP, QUIC).
- Planetarium (key 4) and Collision detector (key 5).

## v0.7.x – fixes and the rename
- v0.7.4: start on cards with a small BAR heap.
- v0.7.3: no VRAM growth on resize.
- v0.7.2: no black screen after resize; sound on by default.
- v0.7.1: the project is now called Bitfrost.

## v0.7.0-m3 – panels
- Panels and layouts, bullet time, info card, trigram cube, waterfall.

## v0.6.0-m3c – English and languages
- English repository, UI languages (en, cs, ja, de, zh-CN, es), promo mode,
  key help and legend.

## Milestones before 0.6.0
- M3a: the truthfulness principle (SPEC 3.0, SCENES 0.1).
- M5: sonification.
- M2: L7 parsers, file names, flow labels.
- M1: live capture, pcap replay, bench.
- M0: renderer, rain, HUD, snapshot.
