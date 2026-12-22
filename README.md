# Bitfrost

Live visualization of network and disk traffic in the style of the Matrix rain,
with sound and a passive anomaly Watcher.

![The home demo in promo mode: rain, waterfall, planetarium and flocks](docs/img/panels.png)

Every column is a connection, every drop is real packets, every shape is a
packet type and every colour is a kind of traffic. **Nothing on screen is
random**: speed, size, brightness, colour and sound all come from the data
(SPEC 3.0, SCENES 0.1). The demos stage packets, never pictures or verdicts:
they build real Ethernet frames that go through the same classifier and the
same detectors as a live capture.

> **Beta.** Bitfrost 0.11 is still a beta. Things change between versions.
>
> **Legal note.** Capture traffic only on networks you own or are explicitly
> authorized to monitor. Recording other people's traffic may be illegal where
> you live.

## Contents

- [Quick start](#quick-start)
- [Launcher menu](#launcher-menu)
- [This host](#this-host)
- [Mirror port](#mirror-port)
- [Recommended hardware](#recommended-hardware)
- [Install](#install)
- [Permissions](#permissions)
- [Scenes and panels](#scenes-and-panels)
- [What the Watcher detects and what it does not](#what-the-watcher-detects-and-what-it-does-not)
- [Demo profiles](#demo-profiles)
- [Keys](#keys)
- [Privacy and promo mode](#privacy-and-promo-mode)
- [Lobby screen](#lobby-screen)
- [Configuration](#configuration)
- [Languages](#languages)
- [Limits](#limits)
- [Licence](#licence)

## Quick start

```sh
bitfrost                               # launcher menu (demo, live capture, replay, settings)
bitfrost demo                          # built-in household demo (marked DEMO), no privileges
bitfrost replay capture.pcapng --loop  # replay a capture
bitfrost run -i eth0                   # live capture (needs CAP_NET_RAW, see Permissions)
bitfrost watch -i eth0                 # the Watcher without a window: anomalies to stdout
bitfrost --kiosk                       # lobby screen: fullscreen, scenes in rotation
bitfrost snapshot --out shot.png       # offscreen render without a window
```

Useful options: `--lang en|cs|ja|de|zh-CN|es`, `--privacy lab|office|stealth|promo`,
`--legend`, `--mute` (sound is on by default), `--layout 1|2|1+2|2x2|3x3`,
`--scene rain|waterfall|trigram|planetarium|collider|yggdrasil|flocks`,
`--profile home|office` (demo profile), `--traffic 0|1|2|3` (demo load),
`--quality auto|low|medium|high|ultra`, `--sound-scheme ambient|retro|minimal|off`.
`bitfrost --help` and `bitfrost <command> --help` list everything.

## Launcher menu

`bitfrost` without a command (a double click on Windows) opens the launcher
menu; `F10` or `Esc` opens it again while running (`Esc` first closes an
open card or overlay; `Q` always quits). Behind the menu the chosen mode
keeps running, dimmed and blurred: the background is the real capture or the
demo, never a decorative animation. Everything works with the keyboard
(arrows, `Enter`, `Esc`) and the mouse.

- **Start demo** – the home or the office profile (moving the selection
  switches the demo behind the menu).
- **Start live capture** – pick an interface; the one with the default route
  is preselected (Linux).
- **Replay a pcap file** – type a path, or pick a capture found in the working
  directory or in Downloads.
- **Settings** – language, privacy level, sound scheme and volume, quality
  preset, default layout, and what happens at the next start without a
  command: the menu, the demo, live capture directly, or kiosk mode (see
  [Lobby screen](#lobby-screen)). Saved at once to
  `settings.toml` next to the config file (it overrides `bitfrost.toml`;
  command-line options override both).
- **Devices** – the devices remembered from live captures (MAC, vendor,
  randomized flag, your name, first and last seen): rename them, switch the
  orange return alert per device, or mark one as not known (it is reported as
  new again). Saved to the known-devices state file; not listed at the
  stealth and promo privacy levels.
- **About** – what Bitfrost does and does not do, the measured hardware
  below, the project page and a Bitcoin donation QR code with the address as
  copyable text.

Without a mode the menu is always the first thing shown, already over the
dimmed background – also from the desktop entry and the AppImage, which start
plain `bitfrost`. Only Settings → start mode "demo", "live" or "kiosk"
(start directly) skips it; a fresh install has no `settings.toml` and shows the
menu. A mode given on the command line (`bitfrost demo`, `run`, `replay`)
starts directly; the menu is then one key away.

## This host

On a live capture "this host" comes from the operating system, never from
the traffic: every address (IPv4 and IPv6) of the capture interface
(getifaddrs on Linux) and the gateway of its default route (the kernel
routing table). If the interface has several addresses, all of them are this
host; a busier machine on the same network is not. The addresses appear on
the Planetarium star, as "this host" on the Topology map (whose gateway is
the routing table's), in the info card of a flow of this host and in
`bitfrost diag` (which uses GetAdaptersAddresses on Windows). Only a pcap
replay of a capture taken on one host, and the demo, infer this host from
the flows (the private address that is the local side of the most flows),
and it is then labelled "inferred from traffic". On a mirror port there is
no this host at all – see the next section.

## Mirror port

A capture interface can also hang on a switch **mirror port** (Cisco calls
it SPAN, others port mirroring or a monitor port): the switch copies the
traffic of other ports – a backbone uplink, a server VLAN – to it. Such an
interface sees only other hosts' traffic and usually has no IP address, or
only a management address that barely appears. "This host" then makes no
sense, and Bitfrost does not invent one.

Setting up the switch (in general terms; the menu names differ): choose the
source ports or VLANs and the direction (both), choose the destination port,
and connect the capture machine's interface to that destination port. Bring
the interface up without an address (or with only a management address) and
start Bitfrost with `--promisc`, because the mirrored frames are addressed
to other MACs and the network card drops them otherwise:

```sh
sudo ip link set eth1 up
bitfrost run -i eth1 --promisc            # auto: mirror mode is detected
bitfrost run -i eth1 --promisc --mode mirror --gateway 10.20.0.1 --local-net 10.20.0.0/16
```

**Capture mode** (`--mode`, `[capture] mode`): `auto` (default), `host`,
`mirror`. `auto` switches to mirror mode when the interface has no address,
or when fewer than 2 % (`[capture] mirror_share`) of the packets of the
first 30 s involve the interface's own addresses; every following 30 s is
evaluated again, so the mode follows the traffic if the cabling changes. A
pcap replay has no interface: there one address on at least 80 % of the
unicast packets means the capture was taken on that host, otherwise it is
treated as a mirror capture. The HUD shows the mode in effect and why
("live eth1 · mirror port · its addresses in 0.0 % of the packets"), and so
does the key help; `bitfrost diag` shows the configured mode and what each
interface starts with.

What is **inferred** in mirror mode, never invented:

- **The gateway** – the MAC behind which the most distinct off-subnet
  addresses are reached, confirmed by a DHCP router option and the ARP
  binding of that router address where they are seen. Several gateways are
  allowed (a second uplink with comparable traffic). The gateway is the
  centre of the Planetarium and the hub of the Topology map, labelled
  "inferred"; its info card lists the evidence (how many off-subnet
  addresses, DHCP, ARP). If no gateway can be inferred (only LAN-internal
  traffic), the Planetarium centre is a neutral "observed network" that says
  so.
- **The local networks** – private ranges, every address an ARP packet names
  and the subnet of a DHCP lease. Everything inside is LAN, everything else
  Internet, in all scenes and the Watcher.
- **The on-link networks** – the subnets the mirrored hosts sit on (in host
  mode: the interface's own prefixes). Only an on-link address is paired with
  the source MAC of its packets; a host reached through a router arrives with
  the router's MAC and is identified by its address alone, so it never merges
  into the gateway. They are the `--local-net` networks if given, else every
  address ARP names, the subnet of a DHCP lease and the /24 (IPv6: /64) of
  each address that is the only one its MAC sends from, unless that MAC is a
  router. Inferred networks are trusted after the first 30 s; until then the
  Watcher judges no address (new devices, returns, foreign DNS wait), which
  `--local-net` avoids.
- **RTT** is measured between the observed pairs and labelled "between the
  two hosts (mirror port)". The Watcher runs on every observed host; new
  devices, return notices and the known-devices memory work per observed MAC.

**Overrides**: `--gateway <IP or MAC>` (repeatable; `[capture] gateway`)
replaces the inferred gateway; `--local-net <CIDR>` (repeatable;
`[capture] local_nets`) makes exactly these networks local – useful when a
LAN uses public addresses, or when a private range beyond a router should
count as remote. `run`, `watch`, `replay` and `snapshot --replay` accept all
three options.

A mirror port shows other people's traffic; the [legal note](#bitfrost)
above applies in full.

## Recommended hardware

Measured on real machines (rc5):

| Hardware | Result |
|---|---|
| NVIDIA GTX 1050 Ti | 60 fps at 2560×1440 in every scene |
| Intel HD Graphics 520 (Panasonic Toughpad) | over 30 fps at Full HD in the rain scene |
| Software rendering (WARP, no GPU) | about 15 fps in reduced mode |

**Quality presets** (Low, Medium, High, Ultra; Settings, `--quality`,
`[view] quality`): higher presets show more of the real data – lower
sampling ratios (more points, comets, pulses and tracks from real events),
a longer trigram history – and render sharper (full resolution and bloom;
Ultra renders at 1.5× and scales down, i.e. supersampling). None adds an
effect without data. By default the preset is chosen from the GPU time
measured during the first seconds and steps down one level when the frame
rate stays below 30 fps for 5 s; the HUD then shows "quality … · lowered".

**Sound schemes** (Settings, `--sound-scheme`, `[audio] scheme`), all bound
only to real events: **Ambient** (default; the chord follows the traffic mix
and phase, throughput opens a filter instead of only raising the volume,
stereo from the origin – LAN left, Internet right, multicast in the centre –
and sparse notes from single events), **Retro terminal** (short beeps and
clicks), **Minimal** (only anomalies and returning devices) and **Off**.

## Install

Download version 0.11.0 from the
[release page](https://github.com/MrRolid/Bitfrost/releases/tag/v0.11.0)
(newer versions: [latest release](https://github.com/MrRolid/Bitfrost/releases/latest)):

| File | For |
|---|---|
| [`bitfrost_0.11.0_amd64.deb`](https://github.com/MrRolid/Bitfrost/releases/download/v0.11.0/bitfrost_0.11.0_amd64.deb) | Debian 11+, Ubuntu 20.04+ and derivatives: `sudo apt install ./bitfrost_0.11.0_amd64.deb` |
| [`bitfrost-0.11.0.x86_64.rpm`](https://github.com/MrRolid/Bitfrost/releases/download/v0.11.0/bitfrost-0.11.0.x86_64.rpm) | Fedora, openSUSE, RHEL 9 and similar: `sudo dnf install ./bitfrost-0.11.0.x86_64.rpm` |
| [`Bitfrost-0.11.0-x86_64.AppImage`](https://github.com/MrRolid/Bitfrost/releases/download/v0.11.0/Bitfrost-0.11.0-x86_64.AppImage) | any distribution: `chmod +x` and run. Demo and replay only (see Permissions) |
| [`bitfrost-0.11.0-linux-x86_64`](https://github.com/MrRolid/Bitfrost/releases/download/v0.11.0/bitfrost-0.11.0-linux-x86_64) | the bare binary |
| [`bitfrost-0.11.0-windows-x86_64.zip`](https://github.com/MrRolid/Bitfrost/releases/download/v0.11.0/bitfrost-0.11.0-windows-x86_64.zip) | Windows 10/11: demo and pcap replay; no live capture yet; provided as is, CI-tested only |

The packages install `/usr/bin/bitfrost`, a desktop entry, an icon and the
man page `bitfrost(1)`, and grant the capture capabilities (below).

Requirements: **glibc 2.31 or newer** (the Linux build runs on Ubuntu 20.04),
ALSA (`libasound.so.2`), and a GPU driver with Vulkan or OpenGL ES 3 (DX12 or
Vulkan on Windows); a software renderer such as lavapipe works, slowly.

### Windows

**Linux is the primary platform.** The Windows builds are provided as is:
they are built and smoke-tested in CI only and have not been tested by the
author on real Windows hardware. Feedback and bug reports via
[GitHub issues](https://github.com/MrRolid/Bitfrost/issues) are welcome.

The zip runs the **demo and pcap replay**; live capture is not there yet.
Double-click `bitfrost.exe` to open the launcher menu; from a terminal use
`bitfrost-console.exe` (the same program as a console application, so its
output shows). Graphics fall back from Direct3D 12 to Vulkan, OpenGL and
finally the WARP software renderer, so it also starts on a machine without a
usable GPU (a virtual machine without 3D acceleration, an old laptop with
integrated graphics). Software rendering is slow but works: the HUD then says
"reduced mode" (half resolution, no bloom, no trails, fewer particles).
`bitfrost-console.exe diag` lists every adapter with its backend, driver,
features and limits, which one would be chosen and why, this host's addresses
and gateway from the system, the sound devices and the built-in files. If something fails, a message box explains the cause and
what to try; the log is always written to `%LOCALAPPDATA%\Bitfrost\bitfrost.log`
(on Linux to stderr and `~/.local/state/bitfrost/bitfrost.log`). CI runs
`diag`, renders demo frames and starts the window on a runner without a GPU.

From source (current stable Rust, at least 1.88 for let-chains; ALSA headers):

```sh
cargo build --release -p bitfrost
```

## Permissions

Bitfrost never needs root and never runs as root. Live capture (`run`,
`watch`) needs `CAP_NET_RAW`, and `CAP_NET_ADMIN` for `--promisc`, as file
capabilities on the binary:

- **.deb / .rpm**: the post-install script runs
  `setcap cap_net_raw,cap_net_admin+ep /usr/bin/bitfrost`. If that fails (no
  `setcap`, a file system without extended attributes) it says so; run the
  command yourself.
- **Bare binary**: `sudo setcap cap_net_raw,cap_net_admin+ep ./bitfrost-<version>-linux-x86_64`
  once, and again after every update (replacing the file drops them).
- **AppImage**: cannot keep capabilities (the binary lives in an image that
  is mounted with `nosuid` at run time, and such mounts ignore file
  capabilities). Demo and replay work as is; for live capture use the
  .deb / .rpm, or run `--appimage-extract` and `setcap` the extracted
  `squashfs-root/usr/bin/bitfrost`.

Without the capability `bitfrost run` prints the exact `setcap` command.

## Scenes and panels

![Rain with an ARP spoofing alert and its evidence card](docs/img/rain-alert.png)

The window is split into panels (`G` cycles the layouts 1, 2, 1+2, 2x2, 3x3);
each panel shows one source with one scene and has its own camera:

1. **Rain** – every column a connection, every drop real packets.
2. **Waterfall** – a 3D spectrogram, port × time: known services in fixed lanes on
   the left, other ports on a log scale; height = volume, colour = dominant kind.
   A port scan draws a diagonal ridge, a regular beacon a row of dots.
3. **Trigram cube** – every three consecutive payload bytes are a point in a
   256³ cube; the position is only the value of the bytes. Framed regions with
   captions show where ASCII text and zero / low bytes gather, "uniform fog" is
   encrypted or compressed data. Points are coloured by where the sampled packet
   came from (LAN unicast, multicast / broadcast, Internet); a live caption puts
   the last second into numbers ("88 % uniform: mostly encrypted · 7 % text"),
   and `D` splits it into a LAN and an Internet cube side by side.
4. **Planetarium** – this host is the star (labelled with its addresses, see
   [This host](#this-host); on a [mirror port](#mirror-port) the inferred
   gateway), remote hosts are planets: orbit radius =
   measured RTT (log scale; hosts without an RTT sample wait on a dashed outer ring),
   size = volume of the last minute, motion along the orbit = bytes, moons = active
   connections, comets = packets, a scanner flies straight through as a rogue body.
5. **Collision detector** – every new connection is a collision in the centre, its
   packets fly out as tracks (curvature = packet size, bending side = direction),
   the calorimeter collects bytes by port, identified protocols hit the muon
   chambers, a new SNI, file or anomaly fires a TRIGGER.
6. **Yggdrasil** – the DNS tree, grown only from real DNS, mDNS and LLMNR questions:
   root = resolver, branches = TLD → domain → subdomain, leaves = names (green
   answered, red ring NXDOMAIN, white bud waiting); a leaf yellows toward the end
   of its TTL and falls when it expires. Every panel keeps the last five minutes
   of DNS, so the tree opens with what was asked. Browsers and many systems use
   DNS over HTTPS / TLS, which is encrypted: when no plain DNS arrives for a
   minute, the root says so and counts the encrypted DNS flows (DoT, DoH to
   well-known resolvers) instead of leaving the panel dark. A branch that looks like
   a DNS tunnel is red and names the client that asks.
7. **Flocks** – one bird per active connection, flocks by kind of traffic around their
   nests; flight speed = packets per second; an anomaly is a red predator the
   flocks scatter from.
8. **Topology map** – a hologram table of every host the capture has seen: the
   LAN on the left grouped by subnet around the gateway, the Internet on the
   right in groups by provider (AS), owner (by server name) or top-level domain
   (`O` cycles). Nothing vanishes: idle hosts dim and show "last seen". Edges
   are real flows (thickness = throughput, colour = class, multicast dashed).
   Switches appear only when they announce themselves (LLDP, CDP, STP). Hosts
   without data for the current grouping go to "unknown", never a guess. The
   culprit of an anomaly is red, a new device flashes. Traffic between two hosts
   on the same subnet is a direct edge; only traffic leaving it runs via the
   gateway. The gateway is labelled
   with the routing table's gateway address and its own MAC. Only hosts on the
   capture interface's own subnets are paired with a MAC: a private subnet
   reached through the router (its packets carry the router's MAC) is shown by
   address as a separate group "behind the gateway" – and as ordinary hosts in
   every other scene.

| | |
|---|---|
| ![Waterfall](docs/img/waterfall.png) | ![Planetarium](docs/img/planetarium.png) |
| ![Collision detector](docs/img/collider.png) | ![Yggdrasil](docs/img/yggdrasil.png) |

The provider grouping uses a bundled offline snapshot of DB-IP's IP to ASN Lite
database (**IP to ASN data: DB-IP.com**, CC BY 4.0, snapshot 2026-12; no lookup
leaves the machine). [`assets/asn/README.md`](assets/asn/README.md) says how to
refresh it. Documentation and private addresses have no AS, so the demos show
their Internet peers as "unknown" under that key; `O` switches to owner or
top-level domain.

RTT is measured passively (TCP handshake and data/ACK timing with Karn's rule,
DNS, ICMP echo, QUIC Initial); Bitfrost never sends a packet.

`Space` is bullet time: everything freezes and the active panel's camera circles
the frozen moment. Click any object for its info card (protocol, peer, name,
volume, age, RTT, class, entropy). Panels are configured in `[layout]` of the
config file, which is reloaded while Bitfrost runs.

Scene labels scale with the panel and the display: 9 to 13 logical pixels
times the display scale factor, never more than 1/30 of the panel height and
never below 9 px, so a small window or a 3x3 grid keeps them in proportion.

## What the Watcher detects and what it does not

![The home demo: a staged ARP spoofing episode](docs/img/demo.gif)

The Watcher looks at the same packets as the scenes and marks what looks like
an attack or a misconfiguration. It is **passive**: it never sends a packet and
**never blocks** anything. It is a visual aid, **not an IDS**: no signatures,
no payload rules, no guarantees.

During the first two minutes (`learn_seconds`) it learns the network: devices,
gateway, DHCP server, IPv6 routers and DNS resolvers. Anything you write in
`[watch]` is trusted from the start.

Live capture remembers every device it sees, per interface, in
`~/.local/state/bitfrost/devices-<interface>.tsv` (MAC, first and last seen,
vendor, the names it announced over mDNS / DHCP / NetBIOS). A device seen in
any earlier run is never "new", so a quiet device that sleeps through the
learning window (a Raspberry Pi that only announces itself now and then) is
not reported again. Delete a line or the file to forget devices, or set
`remember_devices = false` in `[watch]`. Demo and replay never read or write
it.

| Detector | Reports | Severity |
|---|---|---|
| ARP spoofing | an IP address moves to another MAC while its owner is still active; the gateway is the worst case | alert (gateway) / warning |
| Rogue DHCP | DHCP offers from an unknown server, or a known server handing out a different gateway or DNS | alert |
| Rogue IPv6 RA | router advertisements from an unknown router, a spoofed router, lifetime-0 tricks; prefix and DNS changes | alert / warning |
| LLMNR / NetBIOS / mDNS poisoning | a host answering names that are not its own, or many names | alert (mDNS: warning) |
| MAC flood | far more new MACs per second than usual | alert |
| SYN flood, RST storm | far more half-open SYNs or resets per target than usual | alert / warning |
| Port scan | one source probing many ports of a target | warning |
| New device | a MAC not seen while learning, in an earlier live run or in `known_macs` | warning |
| Foreign DNS | a device asking a resolver nobody configured (grouped per device) | info |
| Suspected DNS tunnel | one client asking under one domain in at least three of four suspicious ways within two minutes: many different names, long encoded-looking names, mostly TXT / NULL / CNAME questions, much data carried; "looks like a DNS tunnel", not proof | warning |
| Unencrypted login | a password sent unencrypted: HTTP Basic, FTP, POP3, IMAP, SMTP, Telnet; one line per client, server and protocol with a counter | warning |
| Device returned | a known device sending again after a long silence (see below) | notice |

What it deliberately does **not** report: gratuitous ARP at boot, a DHCP
lease that moves an address after a quiet period, VRRP / HSRP / CARP virtual
MACs, DHCP renewals, normal mDNS announcements, the Bonjour sleep proxy, CDN
and cloud host names, blocklist and antivirus lookups over DNS, reverse DNS,
SPF / DKIM / DMARC records, logins after STARTTLS or over TLS, anonymous FTP.
SPEC 2.7 lists every rule and threshold.

**Logins and privacy.** The unencrypted-login detector only notes *that* a
password was sent. The password and the user name are never kept, logged,
shown or hashed, and not even their length: such a packet has no payload
sample and counts as 64 bytes. The evidence is the protocol, the client, the
server and the port. (A password typed over Telnet is one packet per key;
those packets are shown like any others.)

**On and off.** Settings → Detectors switches every detector on or off, at
once and for the running source; `disable = [...]` in `[watch]` does the same
in the config. `dns_tunnel_ignore` there lists the few services that send
data in DNS by design (antivirus and mail reputation lookups).

Severity decides how loud it is: **info** is a line in the anomaly box,
**notice** (orange ◆) adds a line in the event log and a soft chime,
**warning** adds a sound (earcon), **alert** adds a red glitch over every
panel and enlarges the box. Repeats aggregate into one line with a counter
(`×12`). Click a line (or the box) for the evidence: detector, rule in plain
words, addresses and MACs with vendor, first and last time, packet count.
Every scene highlights the device the evidence names (the scanner, the new
device, the ARP poisoner by its MAC, the rogue server), never the other end
of its connection.

**Device names.** Give devices names in `[devices]`
(`"aa:bb:cc:dd:ee:ff" = "Living room TV"`) or in the window: open the info
card of a LAN device, press `N`, type a name, `Enter` saves it (live capture
writes it to the known-devices file; demo and replay keep it for the
session), `Esc` cancels, an empty name removes it. Names appear in the scene
labels, the info card, the anomaly box, the event log and `bitfrost watch`,
next to or instead of the vendor. Promo shows fake names, stealth hides them.

**Randomized MACs.** Phones and laptops often use a randomized
(locally administered) MAC per network, and some rotate it. Bitfrost marks
such devices as "randomized MAC" in the info card, the labels, the anomaly
evidence and `bitfrost watch`. Names, the known-device memory and return
notices follow the MAC, so a device that rotates its MAC appears as a new
one. When the new MAC announces the same DHCP or mDNS host name as a device
you named, it shows "possibly <name>" – a hint only; nothing is merged
automatically.

**Return notices.** A known device that sends again after being silent
longer than `absent_after` (default `"2h"`; silent = no packet from its MAC)
gives an orange notice such as "Kids tablet is back after 2 h 14 min": a
known MAC reappearing after an absence is security relevant (a cloned MAC, a
device back from outside the network). `[watch.return]` sets the time,
`watch = [...]` limits it to some MACs or names (empty = every known device),
`enabled = false` switches it off. It uses capture time, so replay and both
demos (they wait minutes, not hours) show it too.

What it **cannot** see:

- **A switched network shows only your own traffic** plus broadcast and
  multicast (ARP, DHCP, mDNS, LLMNR, RAs). ARP spoofing aimed at other
  machines, scans between other hosts, or their DNS stay invisible unless you
  capture on a mirror (SPAN) port, a hub, the router itself or with
  `--promisc` on a network where it helps (Wi-Fi in monitor mode is planned).
- **Encrypted protocols** stay encrypted: DNS over HTTPS / TLS, VPNs and TLS
  content are invisible, so the foreign-DNS and DNS tunnel detectors only see
  plain DNS. **DNS over HTTPS (DoH) and DNS over TLS (DoT) are not covered**: a
  tunnel inside them is not found.
- **A slow DNS tunnel** (a few names a minute) stays below the thresholds, and
  logins are recognised on the usual ports (HTTP on any port).
- **Anything that looks normal**: a careful attacker who stays below the
  thresholds or uses a learned device is not reported.
- **Before learning ends** the network's normal state is still being learned.

`bitfrost watch` runs the Watcher without a window: each anomaly with its
evidence goes to stdout as it happens, a summary per detector every 10
minutes (`--summary-every`) and on exit; `--json` writes one JSON object per
line. It takes the capture options of `run`, or `--replay FILE`, or `--demo`.

```text
$ bitfrost watch --demo
t+153.0s  ▲ ALERT  ARP spoofing 192.168.1.1 gateway now at 00:1b:21:9a:5f:71 (Intel)
    detector: ARP spoofing
    rule: A device claims the gateway's IP address with its own MAC while the real gateway is
          still active. Devices that believe it send their internet traffic through it (man in the middle).
    claimed address: 192.168.1.1
    claimed by: 00:1b:21:9a:5f:71 (Intel)
    real owner: 50:c7:bf:5e:10:01 (TP-Link)
    sent to: 00:11:32:8c:4e:20 (Synology)
    ARP message: unsolicited reply
    packets: 1, seen t+153.0s – t+153.0s  [#2]
```

(A live capture or a replay prints UTC times instead of `t+`.)

## Demo profiles

`bitfrost demo` (and `snapshot`, `watch --demo`, `audio-render --demo`) has two
profiles:

- **home** (default): a household of about thirty devices behind a router at
  192.168.1.1: Home Assistant, Shelly relays, ESPHome BLE proxies, a NAS, a
  printer, a Chromecast and a TV, Sonos speakers, phones, laptops, a doorbell
  camera, a console, a robot vacuum. The generator builds real Ethernet frames
  and feeds them through the same classifier as a replay. Public peers use only
  the documentation ranges (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24,
  2001:db8::/32) and fictional `.example` names; MAC prefixes match the vendors.
  So that the topology map can group the Internet by provider, both demo
  profiles give the documentation ranges a small table of **fictional**
  providers (invented cloud, CDN and ISP names on the RFC 5398 documentation
  AS numbers 64500–64510), used only in demo mode and marked "demo data" in
  the legend and the info card. Real captures use only the real ASN snapshot.
- **office**: a busy office machine with every traffic class. `--scan` adds wide
  port scans. It stages its own ARP spoofing, rogue DHCP, LLMNR poisoning, a DNS
  tunnel, an unencrypted login and a colleague's laptop coming back from lunch, and learns its devices for 15 s
  instead of two minutes.

The home profile plays a deterministic ten-minute timeline that loops; the HUD
badge names the phase ("DEMO · port scan"):

| Phase | Time in the loop | What happens |
|---|---|---|
| evening | 0–16 s | devices check in (ARP, DHCP), sensor polls, light browsing |
| port scan | 16–50 s | attack: the compromised garage camera scans the NAS, then the router |
| streaming | 50–150 s | the TV streams over TLS, later the Chromecast over QUIC; a print job |
| ARP spoofing | 150–180 s | attack: a compromised laptop poisons the NAS and Home Assistant: "the gateway is at my MAC" |
| calm | 180–230 s | only polls, keepalives and a little browsing |
| music | 230–290 s | the Sonos speakers play a group stream |
| firmware updates | 290–340 s | the Shelly relays, the TV and the console download updates |
| new device | 340–380 s | attack: an unknown phone joins (DHCP, then traffic) |
| rogue DHCP | 380–410 s | attack: a guest's travel router answers DHCP with its own gateway and DNS |
| backup | 410–480 s | the laptop backs up to the NAS, the NAS to the cloud |
| LLMNR poisoning | 480–510 s | attack: the camera answers name queries for "nass" and "wpad" |
| night, calm | 510–600 s | sensors and keepalives; the vacuum uploads its map; the household phone (seen in the evening) comes home at 518 s: a return notice |

The demos compress time: the home demo's `[watch.return]` waits 5 minutes
instead of 2 hours, the office's 2 minutes (a two-hour lunch becomes two
minutes). The office episodes, first occurrence (they repeat at varying
intervals, the lunch every 300 s):

| Episode | First at | What happens |
|---|---|---|
| port scan | 9 s | an outside address probes a workstation (`--scan`: the whole port range) |
| new device | 21 s | an unknown MAC announces itself |
| ARP spoofing | 33 s | a compromised workstation claims the gateway's address |
| rogue DHCP | 47 s | a travel router answers DHCP with its own gateway and DNS |
| LLMNR poisoning | 61 s | the compromised workstation answers every name query |
| DNS tunnel | 62 s, found at 72 s | the compromised workstation sends data out in DNS questions under `example.net` |
| unencrypted login | 75 s | a workstation logs in to an old file server over plain FTP; later logins only raise the counter |
| back from lunch | 140 s | the colleague's laptop `dana-laptop`, seen while learning, returns: a return notice |

The attacks are only packets; the detectors find them on their own.
`--traffic` scales the load (0 = silence, 1 calm, 2 normal, 3 busy). The same
`--seed` gives the same packets and the same pictures.

## Keys

Press `?` or `F1` for the full key help, and `L` for the legend: it explains
every object and effect of the active scene, with a sample drawn by the same
renderer.

| Key | Action |
|-----|--------|
| `?` / `F1` | key help |
| `L` | legend of the active scene |
| `F2` | switch the UI language |
| `G` | panel layout: 1, 2, 1+2, 2x2, 3x3 |
| `Tab` | next panel (L, ?, S, 1–8, V refer to the active one) |
| `Z` | active panel full screen and back |
| `S` | source of the active panel |
| `1` … `8` | scene of the active panel |
| `V` | trigram cube filter: all / text / encrypted / compressed / one flow |
| `D` | trigram cube: one cube / LAN and Internet side by side |
| `O` | topology map: group the Internet by provider / owner / top-level domain |
| click | info card of the object under the cursor, or of an anomaly line |
| `N` | name the LAN device of the open info card (`Enter` saves, `Esc` cancels) |
| drag, wheel | rotate and zoom a 3D panel |
| `P` | privacy level: lab / office / stealth / promo |
| `H` | HUD on / off |
| `I` | address labels |
| `F3` | performance overlay |
| `M`, `+` / `-` | sound on / off, volume |
| `Space` | bullet time (freeze, camera circles) |
| `B` `T` `K` `X` | bloom, trails, scanlines, CRT |
| `F11` / `F` | fullscreen |
| `F12` | screenshot |
| `F10` / `Esc` | launcher menu (`Esc` closes an open overlay or card first) |
| `Q` | quit |

## Privacy and promo mode

Four levels (key `P`, `--privacy`, `[privacy] level`):

- `lab`, `office` – everything visible.
- `stealth` – addresses, names and readable payload hidden (also in the
  anomaly evidence).
- `promo` – for filming videos: realistic but **fake** identifiers. IPv4/IPv6
  addresses (`promo_ip = "partial"` keeps the first two octets, `"full"`
  replaces the whole address and keeps private ones private-looking), MAC
  addresses (the vendor prefix stays), local names, shares and file paths (the
  extension stays), and optionally public domains (`promo_domains = "fake"`).
  The mapping is consistent within a run (HMAC with a random key held only in
  memory). A PROMO badge is always shown. All screenshots here are promo.

Nothing is written to disk except screenshots, snapshots and renders you ask
for. Bitfrost does not phone home.

## Lobby screen

Kiosk mode is for a screen nobody sits at – a lobby, a kitchen, a lab wall:
`bitfrost --kiosk`, or Settings → start mode "kiosk" for every start without
a command. It starts straight in fullscreen without the menu, captures live
on the default-route interface (where it cannot – no capture permission, or
Windows – it shows the demo, marked DEMO), and hides the mouse pointer a few
seconds after it stops moving. The "? = help  L = legend" hint stays in the
corner; `F10` or `Esc` opens the menu and `Q` quits. The privacy level is
office unless `--privacy`, the config or Settings say otherwise. `--kiosk`
also works with `demo`, `run` and `replay`.

The scenes take turns, driven by the data and never at random:

- every 90 s the next scene of the playlist (rain, planetarium, topology map,
  Yggdrasil, flocks); a scene with nothing to show – Yggdrasil without plain
  DNS, for example – is skipped while it stays empty;
- a new anomaly (a warning or an alert) switches at once to the scene that
  shows its source: a port scan to the planetarium (the scanner is the rogue
  body), SYN floods and RST storms to the flocks (the predator), anything
  about a LAN device – new or returning devices, ARP spoofing, rogue DHCP or
  IPv6 routers, poisoning, MAC floods, foreign DNS, unencrypted logins – to the
  topology map, a suspected DNS tunnel to Yggdrasil (its branch is red). It
  stays at least 60 s; an anomaly for another scene waits for that, then
  the playlist goes on;
- without traffic nothing switches: a still screen means a quiet network.

Switches are a short crossfade, and the HUD says what is on screen and why:
"KIOSK · Planetarium · anomaly: Port scan" or "KIOSK · Rain · rotation".
A scene key (`1`–`8`) still picks a scene; the rotation goes on after the
dwell time.

**Director camera.** In the 3D scenes (planetarium, topology map,
Yggdrasil, flocks, trigram cube) the camera moves only toward real things:

- the source of the current anomaly – the scanner, the new device, the
  rogue DHCP server, the ARP poisoner (by its MAC); for a SYN flood or an
  RST storm, which name no culprit, the flow that carried the most marked
  packets – followed for 20 s;
- otherwise the busiest flow of the last 10 s, when it stands out (at least
  a quarter of the bytes and about 10 kB/s); another flow takes over only
  with 1.5 times its bytes;
- otherwise the calm overview of the whole scene, where the camera stands
  still. Nothing moves the camera at random, and without traffic it never
  moves.

Moves are slow glides (readable from across a room) and every subject is
held at least 12 s. The HUD badge says what the camera follows:
"KIOSK · Planetarium · anomaly: Port scan · following: Port scan source",
"following: busiest flow" or "overview". A subject the scene does not draw
– a host sampled out, a name the DNS tree has not grown, or the trigram
cube, which has bytes but no hosts at a place – leaves the camera on the
overview, and the badge says so.

**Quiet hours.** From 22:00 to 07:00 local time (`quiet_hours`, an empty
string turns them off) the whole picture dims to 30 % of its light
(`quiet_brightness`) and the sound is muted; the badge adds "quiet hours".
An anomaly still shows: it brings full brightness back for its hold, then
the screen dims again. The sound stays muted all night; `M` still decides
whether it plays in the day.

**Burn-in protection.** A lobby screen runs for days, so the whole HUD
moves by a few pixels every 3 minutes along a slow ring (27 minutes a
cycle; the first 3 minutes are unshifted), and a HUD box whose text has not
changed for 10 minutes dims slightly until it changes. This is screen
care, not data, and the legend says so. The scene labels keep out of the
shifted boxes.

```toml
[kiosk]
playlist = ["rain", "planetarium", "topology", "yggdrasil", "flocks"]
dwell = 90                    # seconds per playlist scene
anomaly_hold = 60             # an anomaly keeps its scene at least this long
director_camera = true        # false: the camera only frames the whole scene
quiet_hours = "22:00-07:00"   # local time; "" = never quiet
quiet_brightness = 0.3        # share of the light in quiet hours (0.05–1)
```

All of it is also in the menu: Settings → Kiosk mode (the scenes in the
rotation, time per scene, anomaly hold, director camera, quiet hours from /
until, quiet brightness). A running kiosk takes the changes at once; they
are saved to `settings.toml` once changed there, and then win over
`[kiosk]` in the config.

To start it at login on a Linux desktop, put this file (it is also in the
repository as [`packaging/bitfrost-kiosk.desktop`](packaging/bitfrost-kiosk.desktop))
into `~/.config/autostart/bitfrost-kiosk.desktop`:

```ini
[Desktop Entry]
Type=Application
Version=1.5
Name=Bitfrost (kiosk)
Comment=Live network visualisation on a lobby screen
Exec=bitfrost --kiosk
Icon=bitfrost
Terminal=false
X-GNOME-Autostart-enabled=true
X-GNOME-Autostart-Delay=10
```

Live capture needs the capability from [Permissions](#permissions) (the
packages set it); use a user account that logs in automatically and a
screen that does not blank.

## Configuration

`~/.config/bitfrost/bitfrost.toml` (or `--config FILE`); every key is
optional. [`config/bitfrost.example.toml`](config/bitfrost.example.toml)
documents them: `[general]`, `[view]` (quality preset), `[privacy]`,
`[layout]` (reloaded while running), `[audio]` (including the sound
scheme), `[capture]` (capture mode, gateway, local networks – see
[Mirror port](#mirror-port)), `[watch]` (detectors to switch off, learning time,
known MACs, gateway, DHCP servers, IPv6 routers, resolvers, thresholds),
`[watch.return]` (return notices), `[kiosk]` (the rotation of
[kiosk mode](#lobby-screen)) and `[devices]` (names by MAC). On
Windows the file is `%APPDATA%\bitfrost\bitfrost.toml` or `bitfrost.toml`
next to the exe. The launcher's Settings page writes `settings.toml` in the
same directory; delete it to go back to the config file alone.

## Languages

The UI is natively English. At the first start it follows the system:
`LC_ALL`, `LC_MESSAGES` or `LANG` on Linux (the first one set), the user's
display language on Windows – one of the six below, else English. A
language chosen with `--lang`, `[general] language`, Settings or `F2` wins;
Settings saves only a chosen language, so one taken from the system follows
it when it changes.

- **English** (`en`) – source language.
- **Czech** (`cs`) – written by hand.
- **German** (`de`), **Spanish** (`es`), **Japanese** (`ja`) and **Simplified
  Chinese** (`zh-CN`) are **machine translations awaiting native review**.
  [`assets/i18n/REVIEW.md`](assets/i18n/REVIEW.md) lists the message ids
  added or changed in each release. Corrections are welcome.

## Limits

- Live capture is Linux only (AF_PACKET). Windows and the AppImage run the
  demo and pcap replay; on Windows without a GPU it runs on the WARP software
  renderer (slow, reduced mode). The Windows builds are tested in CI only,
  not by the author on real hardware.
- Disk sources, Wi-Fi monitor mode and remote probes (`probe` / `view`) are
  planned, not done.
- A switched network shows only your own and broadcast traffic (see the
  Watcher section).
- Encrypted content stays encrypted: Bitfrost shows metadata (SNI, ALPN, JA4,
  sizes, timing, entropy), never decrypts.
- The GPU scenes need a real GPU for smooth frame rates; software rendering
  works but is slow (see [Recommended hardware](#recommended-hardware)).

## Licence

GPL-3.0-only, © 2026 Martin Vorel. See [`LICENSE`](LICENSE).
Third-party licences (Rust crates, the fonts M PLUS 1 Code and Noto Sans SC
under the SIL Open Font License 1.1, the IEEE OUI excerpt, and the DB-IP IP to
ASN Lite snapshot under CC BY 4.0 – IP to ASN data: DB-IP.com) are in
[`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).

Security issues: see [`SECURITY.md`](SECURITY.md). Contributing:
[`CONTRIBUTING.md`](CONTRIBUTING.md). Changes: [`CHANGELOG.md`](CHANGELOG.md).
