# Bitfrost UI texts – English (source language).
# Every other file must have exactly the same message ids.
# Keys (F1, P, …) are not translated; only their descriptions.

## Language names (shown in the help overlay and when switching with F2)

lang-name-en = English
lang-name-cs = Čeština
lang-name-ja = 日本語
lang-name-de = Deutsch
lang-name-zh-CN = 简体中文
lang-name-es = Español
hud-lang-switched = Language: { $lang }

## HUD

hud-net-line = net { $pps } pps { $mbit } Mbit/s   disk { $iops } IOPS { $mbs } MB/s
hud-bar-net = net
hud-bar-disk = disk
hud-anomalies = !! ANOMALIES
hud-demo = DEMO
hud-promo = PROMO
hud-privacy = privacy: { $level }
hud-shown = shown 1:{ $n }
hud-shown-ctrl = (SYN/FIN 1:{ $ctrl })
hud-frozen = FROZEN
hud-corner-hint = ? = help   L = legend
hud-kiosk = KIOSK · { $scene } · { $why }
kiosk-why-rotation = rotation
kiosk-why-key = chosen with a key
kiosk-why-anomaly = anomaly: { $detector }
kiosk-cam-overview = overview
kiosk-cam-new-device = following: new device
kiosk-cam-busiest = following: busiest flow
kiosk-cam-anomaly = following: { $detector } source
kiosk-quiet = quiet hours
state-on = on
state-off = off

privacy-lab = lab
privacy-office = office
privacy-stealth = stealth
privacy-promo = promo

audio-muted = sound: muted
audio-quiet = sound: muted (quiet hours)
audio-volume = sound { $vol } %
audio-no-device = sound: no device
audio-error = sound: device error
audio-unsupported = sound: not supported

## F3 performance overlay

overlay-fps = fps { $fps }   cpu { $cpu } ms   gpu { $gpu }
overlay-events = events/s { $events }   dropped { $dropped }   from ring/frame { $drained }
overlay-kernel = dropped by kernel { $kernel }
overlay-particles = particles { $particles }   drops { $drops }  shapes { $shapes }  sparks { $sparks }
overlay-flows = { $flows ->
    [one] { $flows } flow
   *[other] { $flows } flows
}   strings/s { $strings }   dropped spawns { $spawns }
overlay-adapter = adapter { $adapter }
overlay-post = bloom { $bloom }  trails { $trails }  scanlines { $scan }  crt { $crt }

## Ticker tags (short, max. 4 characters)

tag-dns = dns
tag-sni = sni
tag-alpn = alpn
tag-mdns = mdns
tag-dhcp = dhcp
tag-bnr = bnr
tag-http = http
tag-arp = arp
tag-proc = proc
tag-anom = ANOM
tag-file = file
tag-ja4 = ja4
tag-vpn = vpn

## Ticker words (inserted into protocol text)

w-to-us = to us
w-from-us = from us
w-share = share
w-encrypted = encrypted
w-opens = opens
w-negotiated = negotiated
w-looking-for = looking for
w-registers = registers
w-releases = releases
w-empty = empty
w-service = service
w-leaving = leaving
w-reply = reply
w-wants = wants
w-no-sni = no SNI
w-port-scan = port scan
w-ports = ports
w-new-unknown-mac = new unknown MAC

## Traffic classes: short label (HUD bars) and description (legend)

class-plain = plain
class-tls = tls
class-quic = quic
class-vpn = vpn
class-ssh = ssh
class-media = media
class-hi-ent = hi-ent
class-bcast = bcast
class-icmp = icmp
class-disk-r = disk r
class-disk-w = disk w
class-anom = anom

class-desc-plain = Unencrypted data anyone on the way could read (HTTP, DNS, FTP, plain text).
class-desc-tls = Encrypted web and app traffic (HTTPS and other TLS connections).
class-desc-quic = Encrypted web traffic over QUIC (HTTP/3), used by browsers and video services.
class-desc-vpn = Tunnels (WireGuard, IPsec, OpenVPN): traffic wrapped and encrypted as a whole.
class-desc-ssh = Remote terminal and file copying over SSH (encrypted).
class-desc-media = Media and compressed data: video, pictures, archives.
class-desc-hi-ent = Unknown data that looks random – probably encrypted or compressed.
class-desc-bcast = Messages to everyone in the local network (ARP, mDNS, DHCP, discovery).
class-desc-icmp = Network control messages, e.g. ping and "destination unreachable".
class-desc-disk-r = Data read from a disk.
class-desc-disk-w = Data written to a disk.
class-desc-anom = Something unusual worth a look, found by the Watcher (port scan, new device, ARP spoofing, rogue DHCP ...).

## Help overlay (? or F1)

help-title = Keys
help-close = ? / F1 / Esc closes this help
help-group-view = View
help-group-privacy = Privacy
help-group-effects = Picture effects
help-group-sound = Sound
help-group-app = Application
help-key-fullscreen = fullscreen
help-key-hud = show or hide the HUD (with this corner hint)
help-key-overlay = performance overlay
help-key-labels = address labels next to the shapes
help-key-legend = legend: what every object in the scene means
help-key-help = this help
help-key-language = switch language ({ $lang })
help-key-layout = panel layout: 1, 2, 1+2, 2x2, 3x3
help-key-privacy = privacy level: lab / office / stealth / promo (now { $level })
help-key-freeze = bullet time: freeze all panels, the camera circles the frozen moment
help-key-bloom = bloom (glow)
help-key-trails = trails
help-key-scanlines = scanlines
help-key-crt = CRT curvature and colour fringing
help-key-sound = sound on / off (on at start, --mute starts muted)
help-key-volume = volume
help-key-screenshot = screenshot (PNG)
help-key-menu = launcher menu (Esc: after closing a card or overlay)
help-key-quit = quit

## Legend (L)

legend-title = Legend – { $scene }
legend-close = L / Esc closes the legend
legend-section-rain = The rain
legend-section-shapes = Packet shapes
legend-section-colors = Colours – kind of traffic
legend-section-hud = Panels and badges
scene-rain = Rain

legend-rain-column-title = Column
legend-rain-column-body = One column belongs to one connection (a "flow": one conversation between two programs). The same connection keeps its column. When a connection ends, its column falls silent.
legend-rain-drop-title = Falling drop
legend-rain-drop-body = Packets of a connection that have just arrived. Faster drop = more data per second. Longer trail = more packets since the previous drop. Brighter = more bytes. Colour = kind of traffic.
legend-rain-glyph-text-title = Readable letters
legend-rain-glyph-text-body = The actual bytes of unencrypted data, shown as text (web pages, names, commands).
legend-rain-glyph-hex-title = Hex digits
legend-rain-glyph-hex-body = Binary data or bare packet headers, two digits per byte.
legend-rain-glyph-kana-title = Katakana
legend-rain-glyph-kana-body = Encrypted or random-looking data: its bytes mean nothing to an observer, so they are drawn as katakana. The characters change only with a new packet.
legend-rain-text-drop-title = Falling words
legend-rain-text-drop-body = A name recognised in the traffic (web address, file name, device) falls as a readable word. Longer words fall a bit faster so they can be read.
legend-rain-white-head-title = White head
legend-rain-white-head-body = The first character of a drop is white when the data is unencrypted plain text.
legend-rain-shape-cube-solid-title = Solid cube
legend-rain-shape-cube-solid-body = A TCP data packet (reliable connection). Size = packet length, speed = connection throughput, spin = packets per second. From the top = incoming, from the bottom = outgoing.
legend-rain-shape-cube-wire-title = Wire cube
legend-rain-shape-cube-wire-body = A new TCP connection is being opened (SYN). Appears once at the start of a connection.
legend-rain-shape-sphere-title = Sphere
legend-rain-shape-sphere-body = A UDP packet (quick message without a connection), e.g. DNS name lookup. Size, speed and spin as for the cube.
legend-rain-shape-needle-title = Needle
legend-rain-shape-needle-body = A QUIC packet (modern encrypted web, HTTP/3). Points in its direction of travel, spins around its axis.
legend-rain-shape-crystal-title = Crystal
legend-rain-shape-crystal-body = A TLS packet (encrypted connection). The longer the connection lasts, the more facets the crystal has (4, 6, 8, 12).
legend-rain-shape-hex-title = Hexagon
legend-rain-shape-hex-body = A VPN tunnel packet: the hexagon swallows a small sphere – other traffic hidden inside the tunnel.
legend-rain-shape-ring-title = Ring
legend-rain-shape-ring-body = An ICMP message, e.g. ping. A request grows outwards, a reply shrinks inwards, errors grow fast. Size = message length, position = the pair of computers.
legend-rain-fin-title = Disintegrating cube
legend-rain-fin-body = A TCP connection is closed normally (FIN): the cube shrinks into sparks. More sparks = more packets the connection carried, faster sparks = more data.
legend-rain-rst-title = Red flash
legend-rain-rst-body = A TCP connection is cut off abruptly (RST): a red flash with sparks.
legend-rain-wave-title = Wave across the screen
legend-rain-wave-body = A broadcast to the whole local network (e.g. ARP: "who has this address?"). Higher wave = more broadcasts in the last second.
legend-rain-glitch-title = Glitch
legend-rain-glitch-body = The picture tears in red bands when an alert-level anomaly is detected (e.g. ARP spoofing of the gateway or a rogue DHCP server). Warnings and infos do not glitch; it fades in about half a second.
legend-rain-labels-title = Address labels (I)
legend-rain-labels-body = Next to the shapes of the busiest connections: the remote address (one number per line), port and protocol, and a recognised name.
legend-rain-ticker-title = Ticker (bottom left)
legend-rain-ticker-body = Names and messages recognised in the traffic, typed as they arrive: name lookups, web addresses, files, devices. The tag on the left says where it came from.
legend-rain-bars-title = Class bars (top left)
legend-rain-bars-body = Share of each kind of traffic in the bytes of the last seconds, network and disk separately, with packets and data per second above.
legend-rain-anomaly-panel-title = Anomaly panel (bottom right)
legend-rain-anomaly-panel-body = One line per anomaly: time since start, severity (○ info, ◆ notice, ● warning, ▲ alert), what happened, and ×N when it repeated. After an alert the panel grows for a few seconds. Click a line (or the panel) for its evidence.
legend-rain-notice-title = Notice (orange ◆)
legend-rain-notice-body = Between info and warning: a known device came back after a long absence ("Phone is back after 2 h 14 min") – security relevant, it may be a cloned MAC or a device back from outside the network. It goes to the anomaly panel and the event log with a soft chime – no alarm, no glitch. [watch.return] in the config sets the time.
legend-rain-sampling-title = shown 1:N
legend-rain-sampling-body = When there are more packets than can be drawn, only every N-th packet gets a shape (always the same rule, never random). Drops are never thinned out.
legend-rain-demo-title = DEMO
legend-rain-demo-body = The data comes from the built-in generator, not from a real network. The home profile (default) plays a looping timeline of about ten minutes; the badge names its phase, e.g. "DEMO · port scan". Staged attacks are ordinary packets that the detectors have to find on their own.
legend-quality-title = Quality preset
legend-quality-body = Low, Medium, High or Ultra. Higher presets show more of the real data (lower sampling ratios, longer trigram history) and render sharper (full resolution, bloom; Ultra renders at 1.5× and scales down); none adds an effect without data. By default the preset is chosen from the GPU time measured at start and steps down one level when the frame rate stays below 30 fps – the badge then says "lowered". Settings fix a preset.
legend-kiosk-title = KIOSK
legend-kiosk-body = Kiosk mode for a lobby screen (--kiosk): the scene on screen and why it was chosen. "rotation" = the next scene of the playlist after its dwell time ([kiosk] playlist, dwell; a scene without its data is skipped); "anomaly: …" = a warning or alert of a detector switched to the scene that highlights its source, which stays at least anomaly_hold seconds. Nothing is chosen at random; without data the screen stands still.
legend-kiosk-camera-title = Director camera
legend-kiosk-camera-body = Kiosk mode only ([kiosk] director_camera): in the 3D scenes the camera moves only toward real things – the source of the current anomaly, a new device, or the busiest flow of the last 10 s when it carries at least a quarter of the bytes. Without one it rests on the overview and stands still. Moves are slow and each subject is held at least 12 s (an anomaly's source 20 s). The kiosk badge says what it follows ("following: …", "overview"); a subject the scene does not draw leaves it on the overview.
legend-quiet-title = Quiet hours
legend-quiet-body = Screen care, not data: in kiosk mode, during the quiet hours ([kiosk] quiet_hours, local time, default 22:00–07:00) the whole picture dims to quiet_brightness and the sound is muted; the badge says "quiet hours". An anomaly still shows and brings full brightness back for its hold, then the screen dims again.
legend-burnin-title = Burn-in protection
legend-burnin-body = Screen care, not data: in kiosk mode the whole HUD shifts by a few pixels every 3 minutes along a slow ring (27 minutes a cycle), and a HUD box whose text has not changed for 10 minutes dims slightly until it changes. It protects screens that run for days; it shows nothing about the network.
legend-rain-promo-title = PROMO
legend-rain-promo-body = Promo mode for videos: addresses, device and file names are replaced by realistic fake ones. The same real value always gets the same fake value.

## Panels and layouts (M3)

help-group-panels = Panels
help-key-panel = next panel (active panel: L, ?, S, 1–8 and V refer to it)
help-key-zoom = active panel full screen and back
help-key-source = source of the active panel: all, then each source
help-key-scene = scene of the active panel: 1 rain, 2 waterfall, 3 trigram cube, 4 planetarium, 5 collision detector, 6 Yggdrasil (DNS tree), 7 flocks, 8 topology map
help-key-filter = trigram cube filter: all / text / encrypted / compressed / one flow
help-key-split = trigram cube: one cube / LAN and Internet side by side
help-key-group = topology map: group the Internet side by provider / owner / top-level domain
help-mouse-click = click
help-mouse-drag = drag, wheel
help-key-click = info card of the object under the cursor, or of an anomaly line (Esc closes it)
help-key-name = name the LAN device of the open info card (Enter saves, Esc cancels)
help-key-drag = rotate and zoom the camera of a 3D panel
panel-title = { $n } · { $scene } · { $source }
panel-source-all = all sources
panel-source-missing = { $source } (not running)
scene-waterfall = Waterfall
scene-trigram = Trigram cube
toast-layout = Layout { $layout }
toast-layout-reloaded = Layout reloaded from the config: { $layout }
toast-layout-error = Config error – the layout stays as it was (see the log)
toast-source = Source: { $source }
toast-name-saved = Name saved
toast-name-session = Name set for this session (saved only with live capture)
toast-name-removed = Name removed
toast-name-lan-only = Only a device in the local network can be named
toast-scene = Scene: { $scene }
toast-scene-later = Scene { $n } is not available yet
toast-filter = Filter: { $filter }
toast-filter-none = The filter (V) belongs to the trigram cube (key 3)
toast-split-on = Trigram cube: LAN and Internet side by side
toast-split-off = Trigram cube: one cube
toast-topo-group = Topology map: Internet grouped by { $by }
toast-split-none = The split view (D) belongs to the trigram cube (key 3)
toast-quality-lowered = Frame rate below 30 fps: quality lowered to { $preset }
menu-tagline = passive network visualisation
menu-running = Running: { $source }
menu-resume = Back to the visualisation
menu-resume-hint = Close the menu; { $source } keeps running (Esc, F10).
menu-demo = Start demo
menu-demo-hint = Synthetic traffic from the built-in generator: no network access, no capture rights needed. Choose the home or the office profile.
menu-profile-home = Home
menu-profile-home-hint = A household on a mirror port: real packets through the real classifier, a ten-minute timeline with staged attacks the detectors have to find.
menu-profile-office = Office
menu-profile-office-hint = A busy office computer: every traffic class at once.
menu-live = Start live capture
menu-live-hint = Watch a real network interface passively (nothing is sent). The interface with the default route is preselected.
menu-live-unavailable = Live capture is available on Linux only (demo and pcap replay work everywhere).
menu-live-none = No network interfaces found.
menu-live-default = default route
menu-replay = Replay a pcap file
menu-replay-hint = Play a pcap or pcapng capture at its own speed.
menu-replay-path = File
menu-replay-path-empty = (Enter to type a path)
menu-replay-path-hint = Enter, type the path of a .pcap or .pcapng file, Enter again.
menu-replay-start = Start the replay
menu-replay-found = Found here and in Downloads:
menu-settings = Settings
menu-settings-hint = Language, privacy, sound, quality, layout and what happens at the next start. Saved at once.
menu-set-lang = Language
menu-set-privacy = Privacy level
menu-set-privacy-hint = Lab and office show addresses and names, stealth hides them, promo replaces them with invented ones (for screen recordings).
menu-set-scheme = Sound scheme
menu-set-volume = Volume
menu-set-quality = Quality
menu-set-quality-hint = Higher presets show more of the real data and render sharper. Automatic picks one from the measured GPU time and steps down below 30 fps.
menu-quality-auto = automatic ({ $preset })
menu-set-layout = Default layout
menu-set-layout-hint = Panels on screen: 1, 2, 1+2, 2x2 or 3x3 (G switches while running).
menu-set-start = At start
menu-set-start-hint = What Bitfrost does when started without a command: show this menu, start the demo, start live capture on the default-route interface, or kiosk mode for a lobby screen (live capture in fullscreen, the demo where capture cannot start, scenes in rotation).
menu-start-menu = show the menu
menu-start-demo = start the demo
menu-start-live = start live capture
menu-start-kiosk = start in kiosk mode
menu-detectors = Detectors
menu-detectors-hint = Switch each Watcher detector on or off. It takes effect at once, also for the running source, and is saved with the settings.
menu-kiosk = Kiosk mode
menu-kiosk-hint = The lobby screen: which scenes take turns and for how long, the director camera and the quiet hours. Saved with the settings; a running kiosk takes changes at once.
menu-kiosk-scene = Scene: { $scene }
menu-kiosk-scene-hint = In the rotation or not (the number is its place in the playlist). At least one scene stays.
menu-kiosk-in = in rotation
menu-kiosk-out = not in rotation
menu-kiosk-seconds = { $s } s
menu-kiosk-dwell = Time per scene
menu-kiosk-dwell-hint = How long each playlist scene stays before the next one with something to show takes over.
menu-kiosk-hold = Anomaly hold
menu-kiosk-hold-hint = A new anomaly switches to the scene that shows its source and keeps it at least this long.
menu-kiosk-camera = Director camera
menu-kiosk-camera-hint = In the 3D scenes the camera slowly moves to the source of an anomaly, a new device or the busiest flow, and rests on the overview when nothing stands out. Off: the camera only frames the whole scene.
menu-kiosk-quiet-from = Quiet hours from
menu-kiosk-quiet-until = Quiet hours until
menu-kiosk-quiet-hint = Local time. In quiet hours the picture dims and the sound is muted; an anomaly still shows at full brightness for its hold.
menu-kiosk-brightness = Quiet brightness
menu-kiosk-brightness-hint = Brightness of the whole screen in quiet hours.
scheme-ambient = Ambient
scheme-ambient-hint = Chords that follow the traffic mix and phase, brightness from throughput, stereo from the origin (LAN left, Internet right), sparse notes from single events.
scheme-retro = Retro terminal
scheme-retro-hint = Short beeps and clicks for the same real events, no pad.
scheme-minimal = Minimal
scheme-minimal-hint = Only anomalies (the alarm motif) and returning devices (the chime).
scheme-off = Off
scheme-off-hint = No sound.
menu-devices = Devices
menu-devices-hint = The devices known from earlier live captures: give them names, switch the return alert, mark them as known.
menu-devices-hidden = Devices are not listed at privacy level { $level }.
menu-devices-none = No devices yet – live capture remembers the devices it sees.
menu-device-unnamed = unnamed device
menu-device-last = last seen { $time }
menu-device-randomized-short = randomized MAC
menu-device-not-known-short = not known
menu-device-no-alert-short = no return alert
menu-device-title = Device
menu-device-name = Name
menu-device-noname = (none – Enter to type)
menu-device-name-hint = Your name for the device; shown on its node and in the info card instead of the address.
menu-device-alert = Return alert
menu-device-alert-hint = The orange notice when the device comes back after a long absence. Applies from the next live start.
menu-device-known = Known
menu-device-known-hint = Off: the device is treated as never seen and reported as a new device again. Applies from the next live start.
menu-device-mac = MAC address
menu-device-vendor = Vendor
menu-device-randomized = Randomized address
menu-device-names = Announced names
menu-device-first = First seen
menu-device-last-seen = Last seen
menu-device-iface = Interface
menu-on = on
menu-off = off
menu-yes = yes
menu-no = no
menu-about = About
menu-about-hint = What Bitfrost does and does not do, recommended hardware, the project page and how to support it.
menu-about-what-title = What Bitfrost does
menu-about-what = Bitfrost listens passively to the traffic of a network interface (or plays the demo or a pcap file) and draws the packets, flows and anomalies it really sees. Every shape, colour, sound and number comes from real data; nothing is invented for effect.
menu-about-not = It sends nothing, blocks nothing and changes nothing: it is not a firewall, not an intrusion prevention system and not a scanner. Encrypted content stays encrypted; Bitfrost sees sizes, timing, addresses and names that travel in clear text.
menu-about-limits = Limits: on a switched network it sees only this computer's traffic plus broadcast and multicast (other devices need a mirror port). With more events than can be drawn it samples them and says so ("1:N"). A detector reports what looks unusual, not proof of an attack.
menu-about-hw-title = Recommended hardware (measured)
menu-about-hw-1050 = NVIDIA GTX 1050 Ti: 60 fps at 2560×1440 in every scene.
menu-about-hw-hd520 = Intel HD Graphics 520: over 30 fps at Full HD in the rain scene.
menu-about-hw-warp = Software rendering (WARP, no GPU): about 15 fps in reduced mode.
menu-about-hw-note = The quality preset follows the measured GPU time.
menu-about-repo = Project page
menu-about-copy = Copy the Bitcoin address
menu-about-donate = Support the project (Bitcoin)
menu-note-copied = Bitcoin address copied to the clipboard.
menu-note-opened = Opening the project page in the browser.
menu-copy-failed = Cannot use the clipboard ({ $error }); the address is shown below the QR code.
menu-launch-failed = Cannot start: { $error }
menu-back = Back
menu-quit = Quit
menu-quit-hint = End Bitfrost (Q works everywhere).
menu-keys = ↑ ↓ choose · Enter select · ← → change · Esc back · Q quit
menu-keys-edit = Type · Enter save · Esc cancel
toast-group-none = Grouping (O) belongs to the topology map (key 8)
legend-section-panels = Panels, info card, bullet time
legend-section-waterfall = The waterfall
legend-section-trigram = The trigram cube
legend-panel-title-title = Panel title (top right)
legend-panel-title-body = Number of the panel, the scene and the source it shows. Below it the scene's own status line.
legend-panel-active-title = Frame of the active panel
legend-panel-active-body = With more panels the bright frame marks the active one: keys L, ?, S, 1–8, V and bullet time refer to it. Tab moves it, a click too.
legend-info-card-title = Info card
legend-info-card-body = Click any object: protocol, peer, name, volume, age, class and entropy of the flow it was drawn from. A LAN device shows its name (N names it) or its vendor; "randomized MAC" marks a locally administered address: names, the known-device memory and return notices follow the MAC, so a device that rotates its MAC appears as a new one. "possibly <name>" is only a hint from the same announced host name, never merged. Hidden in stealth, made up in promo.
legend-bullet-time-title = Bullet time (Space)
legend-bullet-time-body = Everything stops, the camera of the active panel slowly circles the frozen moment. Counters keep counting; afterwards the scene continues from now, missed events are not replayed.

## Waterfall (scene 2)

wf-axis-port = port →
wf-axis-time = ← time
wf-status = last { $seconds } s · row { $row } s · highest cell { $peak }
legend-wf-row-title = One row = a quarter of a second
legend-wf-row-body = Each row shows the traffic of 0.25 s, the newest at the back; the rows move forward, a minute is visible. Height = bytes in the cell (logarithmic).
legend-wf-color-title = Colour of a column
legend-wf-color-body = The kind of traffic with the most bytes in that cell, colours as in the rain.
legend-wf-lanes-title = Lanes of known services
legend-wf-lanes-body = On the left fixed lanes for well-known services (ssh, dns, http, https, smb…), labelled on the axis.
legend-wf-log-title = Other ports
legend-wf-log-body = Every other port to the right of the lanes, on a logarithmic scale up to 65535.
legend-wf-age-title = Empty cells
legend-wf-age-body = Only cells with traffic are drawn. Without data the waterfall is empty, the floor and the axes stand still.
legend-wf-scan-title = Diagonal ridge = port scan
legend-wf-scan-body = Someone tries many ports one after another: a ridge running diagonally across the ports.
legend-wf-beacon-title = Row of dots = beacon
legend-wf-beacon-body = A connection that calls home at a fixed interval: equally spaced dots on one lane.

## Trigram cube (scene 3)

tri-status = entropy { $entropy } b/B · printable { $printable } % · samples 1:{ $n } · { $filter }
tri-filter-all = all
tri-filter-text = text
tri-filter-encrypted = encrypted
tri-filter-compressed = compressed
tri-filter-flow = one flow
tri-region-text = ASCII text
tri-region-low = zero / low bytes
tri-region-fog = uniform fog = encrypted or compressed
tri-side-lan = LAN
tri-side-internet = Internet
tri-cap-none = no samples in the last second
tri-cap-uniform = { $p } % uniform
tri-cap-text = { $p } % text
tri-cap-binary = { $p } % binary
tri-cap-mixed = mixed
tri-cap-mostly-encrypted = mostly encrypted
tri-cap-mostly-compressed = mostly compressed
tri-cap-mostly-random = mostly random-looking
tri-cap-mostly-text = mostly text
tri-cap-mostly-binary = mostly binary
legend-tri-point-title = A point = three bytes
legend-tri-point-body = Every three consecutive bytes (a, b, c) of a payload sample are a point in a 256 × 256 × 256 cube: the position is the value of the bytes and nothing else (the corners are not places in the network). The colour says where the packet came from. Points fade out within 8 s.
legend-tri-text-title = ASCII text region
legend-tri-text-body = The green inner frame is the printable sub-cube 0x20–0x7E: readable text (HTTP, DNS names, logs) gathers inside it.
legend-tri-binary-title = Planes and lines = binary structures
legend-tri-binary-body = Headers and fixed fields of binary protocols draw planes and lines through the cube.
legend-tri-low-title = Zero / low bytes region
legend-tri-low-body = The amber corner frame holds bytes below 0x20: zero padding, control characters and small binary fields. Zeros alone are a dot at 0, 0, 0.
legend-tri-fog-title = Uniform fog = encrypted or compressed
legend-tri-fog-body = Encrypted and compressed data look random: their points fill the whole cube evenly (compressed data shows faint structure).
legend-tri-lan-title = LAN unicast
legend-tri-lan-body = A sample of a packet whose far side is a device in the local network (private address, unicast).
legend-tri-multicast-title = Multicast / broadcast
legend-tri-multicast-body = A sample of a packet sent to a multicast group or as broadcast (mDNS, SSDP, DHCP, ...).
legend-tri-internet-title = Internet
legend-tri-internet-body = A sample of a packet whose far side is a public address.
legend-tri-origin-unknown-title = Origin unknown
legend-tri-origin-unknown-body = No flow record for the sample yet: its origin is not guessed.
legend-tri-caption-title = Live caption
legend-tri-caption-body = Puts the samples of the last second into numbers by the probe's payload class, e.g. "88 % uniform: mostly encrypted · 7 % text"; "mostly" from 60 %, else "mixed".
legend-tri-split-title = Split view (D)
legend-tri-split-body = Two cubes side by side: the LAN (unicast and multicast) on the left, the Internet on the right, each with its own caption. Samples of unknown origin are in neither.
legend-tri-cube-title = Cube and its regions
legend-tri-cube-body = Corner 00 = bytes 0, 0, 0; the axes a, b, c run to 255. Frames mark the ASCII text region and the zero / low byte region.
legend-tri-filter-title = Filter (V)
legend-tri-filter-body = All / text / encrypted / compressed / one flow (the flow of the last info card).
legend-tri-stats-title = Live statistics
legend-tri-stats-body = Mean entropy of the recent samples (0–8 bits per byte) and the share of points inside the printable sub-cube.
legend-tri-sampling-title = Samples 1:N
legend-tri-sampling-body = The probe takes the first 64 bytes of every 8th packet of a flow (rate limited); with too many samples the cube draws only every N-th. N is the total ratio.

## Info card (click)

card-title = Flow
card-protocol = protocol
card-peer = peer
card-name = name
card-device = device
card-name-edit = new name
card-provider = Provider
card-this-host = This host
card-gateway = Gateway
card-volume = volume
card-volume-value = { $total } (in { $down }, out { $up })
card-age = age
card-age-value = { $age } (idle { $idle })
card-class = class
card-entropy = entropy
card-events = events
card-events-value = { $packets ->
    [one] { $packets } packet
   *[other] { $packets } packets
  }, first at { $first }
card-rtt = RTT
card-rtt-unknown = not measured
card-rtt-value = min { $min } / smoothed { $srtt } ({ $n ->
    [one] { $n } sample
   *[other] { $n } samples
  })
card-rtt-mirror = min { $min } / smoothed { $srtt } between the two hosts (mirror port, { $n ->
    [one] { $n } sample
   *[other] { $n } samples
  })
card-source = source
card-hidden = hidden (privacy)
card-expired = the flow has ended, its statistics expired
card-disk-read = disk read
card-disk-write = disk write
card-hint-trigram = V in the trigram cube: only this flow
card-hint-name = N names this device
card-hint-name-edit = Type a name · Enter saves · Esc cancels
card-hint-close = Esc or a click elsewhere closes the card
legend-sound-title = Sound (top right)
legend-sound-body = The traffic is also played as music, only from real events. Ambient (default): a pad whose chord follows the traffic mix and phase (quiet, calm, normal, busy) and changes only on a bar line when they change; more throughput makes it brighter, not louder; steady flows hold soft tones; single events (new connection, DNS answer, file, broadcast) are sparse notes in the scale; stereo from the origin – LAN left, Internet right, multicast in the middle. An anomaly plays the alarm motif (the only notes outside the key), a returning device a soft chime. Retro terminal: short beeps and clicks; Minimal: only anomalies and returns; Off: nothing (Settings, [audio] scheme). With more events than notes, every N-th plays ("sound 1:N"). "sound 50 %" while it plays, "muted" after M or --mute, "no device" without sound output. + and - change the volume.
gpu-low-scale = GPU memory low – half resolution
gpu-low-bloom = GPU memory low – half resolution, no bloom
gpu-low-trails = GPU memory low – half resolution, no bloom, no trails
hud-reduced = reduced mode: { $reason }
quality-low = Low
quality-medium = Medium
quality-high = High
quality-ultra = Ultra
hud-quality = quality { $preset }
hud-quality-lowered = quality { $preset } · lowered (fps < 30)
gpu-exhausted = GPU memory exhausted – panels not drawn

## Planetarium (scene 4)

scene-planetarium = Planetarium
legend-section-planetarium = The planetarium
pl-no-rtt = RTT not measured
pl-sun = this host
this-host = this host
this-host-inferred = inferred from traffic
mode-host = host
mode-mirror = mirror port
mode-why-forced = set by --mode
mode-why-no-address = the interface has no address
mode-why-quiet = its addresses in { $share } % of the packets
mode-why-own = its addresses in { $share } % of the packets
mode-why-learning = deciding from the first 30 s
mode-why-dominant = replay: one address in { $share } % of the packets
mode-why-no-dominant = replay: no address dominates ({ $share } %)
mode-why-demo = demo
pl-gateway = gateway
pl-observed = observed network
pl-no-gateway = no gateway inferred
gw-inferred = inferred
gw-forced = given with --gateway
gw-evidence-dests = { $n ->
    [one] { $n } off-subnet address behind its MAC
   *[other] { $n } off-subnet addresses behind its MAC
}
gw-evidence-dhcp = DHCP router option
gw-evidence-arp = ARP
card-gateway-evidence = Evidence
help-mode = Capture mode now: { $mode }. Start options: --mode auto | host | mirror, --gateway, --local-net
help-kiosk = Kiosk mode: the scenes take turns from the [kiosk] playlist; an anomaly switches to the scene that shows its source. In the 3D scenes the director camera follows real things (the badge says what). Quiet hours dim and mute; the HUD shifts slightly against burn-in. F10 / Esc opens the menu.
pl-rtt-none = RTT –
pl-status = { $planets } hosts · { $measured } with RTT · comets 1:{ $n } · { $rate }
legend-pl-sun-title = The star = this host (mirror port: the gateway)
legend-pl-sun-body = Size and brightness = total throughput of the last second. Without traffic it glows dimly and stands still. On a mirror port there is no this host: the star is the gateway inferred from traffic, or the "observed network" when none could be inferred.
legend-pl-planet-title = A planet = a remote host
legend-pl-planet-body = Size = bytes exchanged with it in the last minute. Colour = the kind of traffic with the most bytes.
legend-pl-orbit-title = Orbit radius = RTT
legend-pl-orbit-body = The lowest round-trip time measured to the host, logarithmic: rings at 1, 10 and 100 ms. Nearby servers orbit close, the other side of the world far away. Measured passively (TCP handshake and ACKs, DNS, ping, QUIC) – Bitfrost never sends anything.
legend-pl-no-rtt-title = Dashed outer ring = RTT not measured
legend-pl-no-rtt-body = A host without any RTT sample waits on this ring, never at a guessed distance.
legend-pl-motion-title = Motion along the orbit = data
legend-pl-motion-body = A planet advances in proportion to the bytes exchanged (a full turn per 8 MB). An idle host stands still.
legend-pl-ice-title = Icy ring = encrypted
legend-pl-ice-body = Most of the host's bytes in the last minute were encrypted (TLS, QUIC, VPN, SSH).
legend-pl-moon-title = Moons = active connections
legend-pl-moon-body = One moon per connection to the host with a packet in the last 10 s (at most 12, the busiest). A moon moves a fixed step per packet, so its speed is the connection's packet rate.
legend-pl-comet-title = Comets = packets
legend-pl-comet-body = A packet flying between the star and the planet: outward = sent by us, inward = received.
legend-pl-life-title = New host, silent host
legend-pl-life-body = A new host forms from a ring of dust. A host silent for a minute fades out within 5 s.
legend-pl-scanner-title = Rogue body = scanner
legend-pl-scanner-body = A host trying many ports within 5 s (or reported as an anomaly) leaves its orbit and flies straight through the system dragging red comets. It moves only with its probes.
legend-pl-labels-title = Labels
legend-pl-labels-body = The busiest planets (more in a bigger panel), plus selected, new and anomalous ones, show name, address and RTT. The name is the server name (SNI), the name the device announced (mDNS, DHCP), a DNS answer, or the vendor of a LAN device's network card. Hidden in stealth, made up in promo.
legend-pl-sampling-title = comets 1:N
legend-pl-sampling-body = With more packets than comets can show, every N-th packet is drawn (always the same rule). With more than 200 hosts every N-th planet in address order.

## Collision detector (scene 5)

scene-collider = Collision detector
legend-section-collider = The collision detector
col-layer-tracker = tracker L2/L3
col-layer-calo = calorimeter L4
col-layer-muon = muon chambers L7
col-status = { $rate } collisions/s · tracks 1:{ $n } · triggers { $triggers }
legend-col-collision-title = Flash in the centre = new connection
legend-col-collision-body = Every new connection is a collision in the centre; a larger first packet makes a larger flash.
legend-col-track-title = Track = one packet
legend-col-track-body = The first 8 packets of a connection, then every 16th. Colour = kind of traffic; a track is drawn out in 0.35 s and fades within 2.5 s.
legend-col-curvature-title = Curvature = packet size
legend-col-curvature-body = Large packets fly almost straight, small ones curl into a loop.
legend-col-charge-title = Bending side = direction
legend-col-charge-body = Received packets bend one way, sent ones the other – like charges in a magnetic field.
legend-col-jet-title = Jet = one connection
legend-col-jet-body = The tracks of one connection leave around the same angle, derived from the connection (always the same for the same connection).
legend-col-hits-title = Dots in the tracker = layer hits (L2/L3)
legend-col-hits-body = Where a track crosses one of the three tracker layers.
legend-col-calo-title = Calorimeter towers = bytes by port (L4)
legend-col-calo-body = One tower per port lane (known services, then a logarithmic scale). Height = bytes of the last seconds (they decay within seconds), colour = kind of traffic with the most bytes.
legend-col-muon-title = Gold ring in the muon chambers = protocol known (L7)
legend-col-muon-body = A connection whose application protocol is identified (dns, tls, quic…) leaves a hit at its jet angle on the outer barrel, labelled with the protocol.
legend-col-trigger-title = TRIGGER
legend-col-trigger-body = Interesting events: a new server name (SNI), a new file, an anomaly. A red marker with the text at the connection's angle for 4 s; its tracks are drawn brighter.
legend-col-layers-title = Detector frame
legend-col-layers-body = Static: tracker rings (L2/L3), calorimeter (L4), octagonal muon barrel (L7) and the beam axis. Without packets nothing moves.
legend-col-sampling-title = tracks 1:N
legend-col-sampling-body = With more packets than the detector can draw, every N-th eligible packet gets a track (always the same rule); N is the total ratio of packets to tracks.

hud-sound-shown = sound 1:{ $n }
demo-phase-evening = evening, calm
demo-phase-stream = streaming
demo-phase-calm = calm
demo-phase-port-scan = port scan
demo-phase-music = music
demo-phase-update = firmware updates
demo-phase-new-device = new device
demo-phase-arp-spoof = ARP spoofing
demo-phase-rogue-dhcp = rogue DHCP
demo-phase-dns-tunnel = DNS tunneling
demo-phase-llmnr = LLMNR poisoning
demo-phase-backup = backup
demo-phase-night = night, calm

legend-labels-title = Labels
legend-labels-body = Every scene labels in one style: text on a dark, semi-transparent rounded backing. A label that had to move away from its object is joined to it by a thin line. Labels never cover each other or the HUD; without room the least active one is left out.
legend-camera-title = Camera framing
legend-camera-body = In the 3D scenes the camera fits the current content into the panel. It glides only when the content changes (a host, branch or bird appears or leaves) and then stops; it never drifts on its own. Drag to turn, the wheel zooms on top of the fit, R returns.

## Yggdrasil (scene 6)

scene-yggdrasil = Yggdrasil
legend-section-yggdrasil = Yggdrasil, the DNS tree
yg-root = resolver
yg-nx = NXDOMAIN
yg-empty = empty answer
yg-error = error
yg-unanswered = no answer
yg-ttl = TTL { $s } s
yg-tunnel = looks like a DNS tunnel
yg-tunnel-client = client { $client }
yg-no-plain = no plain DNS seen in the last { $s } s
yg-encrypted-note = DNS over HTTPS / TLS is encrypted and cannot be shown
yg-encrypted = encrypted DNS flows (DoH / DoT): { $n }
yg-status = { $names } names · { $rate } questions/min · NXDOMAIN { $nx } · pulses 1:{ $n } · leaves 1:{ $ln }
legend-yg-root-title = Root = the resolver
legend-yg-root-body = Every DNS, mDNS and LLMNR question the probe sees starts here. Its size grows with the questions of the last five minutes. With no plain DNS for a minute the root says so: DNS over HTTPS / TLS is encrypted and cannot be shown; the number of encrypted DNS flows (DoT, DoH to known resolvers) is given.
legend-yg-branch-title = Branch = part of a name
legend-yg-branch-body = A question for api.github.com grows root → com → github.com → api.github.com. No branch exists without a real question behind it. Thickness = questions for names in the branch in the last five minutes (logarithmic). A new branch grows out within a second.
legend-yg-leaf-title = Green leaf = answered name
legend-yg-leaf-body = The name got an answer with records. Leaf size = questions for this name in the last five minutes; the leaf flashes when an answer arrives.
legend-yg-pending-title = White bud = waiting, grey bud = no answer
legend-yg-pending-body = A white bud is a question still waiting for its answer. If none comes within 5 s the bud turns grey.
legend-yg-nx-title = Red ring = NXDOMAIN
legend-yg-nx-body = The resolver says the name does not exist – a typo, an automatic probe (wpad, isatap) or a made-up name worth a look.
legend-yg-empty-title = Pale ring = empty answer, orange ring = error
legend-yg-empty-body = Pale: the name exists but has no record of the asked type (NODATA, often IPv6). Orange: the resolver failed or refused (SERVFAIL, REFUSED…).
legend-yg-ttl-title = Yellow leaf, falling leaf = TTL
legend-yg-ttl-body = An answer is valid for its TTL. The leaf yellows in the last fifth of it and falls when it runs out. Negative and unanswered leaves fall a minute after their last question. A bare branch goes with its last leaf.
legend-yg-graft-title = Dashed cyan arc = CNAME graft
legend-yg-graft-body = The name is an alias: its target grows where it belongs in the tree (often a CDN) and the graft joins the two. The alias lives as long as the shortest record of its chain.
legend-yg-pulse-title = Light pulse = a question
legend-yg-pulse-body = Each question sends a pulse from the root up the branch to its leaf.
legend-yg-tunnel-title = Red branch = looks like a DNS tunnel
legend-yg-tunnel-body = The Watcher measured that one client sends many different, long, encoded-looking names or much data under this domain. The branch and every name under it are red for 60 s after its last note; the label names the domain and the client. The names themselves are not labelled. It looks like a tunnel, it is no proof. Only plain DNS is judged: DNS over HTTPS / TLS (DoH, DoT) is encrypted and not covered.
legend-yg-labels-title = Labels
legend-yg-labels-body = The resolver, the top-level domains and the names with the most questions (more in a bigger panel), plus selected, new and NXDOMAIN ones, with the state or remaining TTL. Hidden in stealth, made up in promo.
legend-yg-sampling-title = pulses 1:N, leaves 1:N
legend-yg-sampling-body = With more questions than pulses can show, every N-th question gets a pulse; with more than 2 500 leaves every N-th in name order is drawn (always the same rule).

## Flocks (scene 7)

scene-flocks = Flocks
legend-section-flocks = The flocks
fl-lan = LAN
fl-nest = { $class } · { $n }
fl-predator = predator (anomaly)
fl-pps = { $pps } packets/s
fl-status = { $birds } birds · { $flocks } flocks · { $predators } predators · birds 1:{ $n }
legend-fl-bird-title = Bird = one active connection
legend-fl-bird-body = Every connection with a packet in the last 15 s is a bird. Size = bytes of the connection (logarithmic), colour = kind of traffic.
legend-fl-speed-title = Flight speed = packets per second
legend-fl-speed-body = The connection's packets per second over the last two seconds. A connection without packets hovers in place – nothing moves without data.
legend-fl-flock-title = Flock and nest = kind of traffic
legend-fl-flock-body = Connections of the same kind gather around their nest. They circle it (direction and distance from the connection itself), keep to the flock's centre and heading, and keep apart from their neighbours – fixed rules, no randomness.
legend-fl-takeoff-title = Take-off: LAN in the middle or the rim
legend-fl-takeoff-body = A connection opened from our side rises from the LAN ring in the middle; one opened by the far side flies in from the rim. Either way it flies to its place at the nest within 2.5 s – a reaction to the new connection; afterwards only its packets move it.
legend-fl-landing-title = Landing = the connection ended
legend-fl-landing-body = After FIN or RST, or 15 s without a packet, the bird sinks to the ground within 2 s and disappears.
legend-fl-predator-title = Red predator = anomaly
legend-fl-predator-body = Packets the detectors marked (a port scan, a new device) form one predator per attacking host. It moves toward the nearest flock only with its marked packets; birds within its dashed circle scatter, as fast as it is active. It fades 10 s after its last marked packet.
legend-fl-labels-title = Labels
legend-fl-labels-body = The LAN, each nest with its kind and number of birds, the predators with the attacker's address, and the fastest birds with name or address and packets per second. Hidden in stealth, made up in promo.
legend-fl-sampling-title = birds 1:N
legend-fl-sampling-body = With more than 2 000 active connections every N-th connection (in a fixed order) is a bird.
scene-topology = Topology map
legend-section-topology = The topology map
topo-status = LAN { $lan } · Internet { $internet } · idle { $idle } · flows { $flows } · by { $by } · hosts 1:{ $n }
topo-by-provider = provider (AS)
topo-by-owner = owner
topo-by-tld = top-level domain
topo-lan = LAN
topo-internet = Internet
topo-gateway = gateway
topo-subnet = { $subnet } · { $n ->
    [one] { $n } device
   *[other] { $n } devices
}
topo-subnet-behind = { $subnet } · behind the gateway · { $n ->
    [one] { $n } host
   *[other] { $n } hosts
}
topo-no-address = no address yet · { $n }
topo-switch = switch ({ $proto })
topo-port = port { $port }
topo-multicast = multicast / broadcast
topo-group = { $name } · { $n }
topo-group-unknown = unknown
topo-demo-data = demo data
topo-alert = anomaly source
topo-new-device = new device
topo-returned = back after an absence
topo-last-seen = last seen { $ago } ago
legend-topo-table-title = The table: LAN and Internet
legend-topo-table-body = A map of every host the capture has seen, from above: the local network on the left half, the Internet on the right, the gateway between them. Nothing vanishes: a host stays on the map after it goes quiet.
legend-topo-gateway-title = Gateway
legend-topo-gateway-body = The device whose MAC address carries the traffic to the Internet (the router). It is the hub of its subnet; flows to the Internet run through it. On a mirror port it is inferred (most off-subnet addresses behind its MAC, the DHCP router option, ARP) and marked so; further gateways are labelled where they stand. --gateway sets it. It is labelled with the routing table's gateway address and its own MAC, never with the address of a host behind it.
legend-topo-lan-host-title = LAN device
legend-topo-lan-host-body = A device in the local network, named by your name for it (N in the info card), its announced mDNS / DHCP host name or the vendor of its network card, else its address. A click opens its info card.
legend-topo-subnet-title = Subnet
legend-topo-subnet-body = Devices are grouped by subnet (IPv4 /24, IPv6 /64): the gateway's subnet as arcs around it, other subnets as rings of their own, in address order. A private subnet reached through the gateway is its own group marked “behind the gateway”: its hosts arrive with the router's MAC, so they are shown by address.
legend-topo-switch-title = Switch
legend-topo-switch-body = A square frame: a switch that announced itself (LLDP, CDP or STP bridge PDUs), with its name and port when it said them. Switches are never inferred from traffic.
legend-topo-net-host-title = Internet host
legend-topo-net-host-body = A remote host with a public address, named by the server name (TLS SNI, DNS) seen for it, else its address.
legend-topo-provider-title = Grouped by provider (O)
legend-topo-provider-body = Internet hosts in groups by their autonomous system (the provider or organization that announces the address) from an offline table bundled with Bitfrost: IP to ASN data by DB-IP.com, CC BY 4.0, snapshot 2026-12. The key O cycles provider → owner → top-level domain.
legend-topo-demo-providers-title = Demo providers (demo data)
legend-topo-demo-providers-body = The demo uses documentation addresses, which belong to no real provider. Only with the demo source they get invented providers (AS numbers reserved for documentation) so that the provider grouping can be shown; such groups and info-card lines are marked "demo data". Live capture and replays use only the real IP-to-ASN snapshot.
legend-topo-owner-title = Grouped by owner (O)
legend-topo-owner-body = Internet hosts by the organization that runs the server name, from a curated table of name suffixes (e.g. *.googlevideo.com → Google). Only domains an organization operates itself are listed.
legend-topo-tld-title = Grouped by top-level domain (O)
legend-topo-tld-body = Internet hosts by the last part of their server name: .cz, .com, .eu, …
legend-topo-unknown-title = Unknown group
legend-topo-unknown-body = A dashed circle: hosts without a data source for the current key (no AS in the table, no server name, no listed owner). A group is never guessed.
legend-topo-multicast-title = Multicast / broadcast
legend-topo-multicast-body = Group addresses (mDNS, SSDP, DHCP, broadcast) are rings in a row behind the gateway; traffic to them is a dashed line, unlike the solid unicast edges.
legend-topo-edge-title = Edge = a flow
legend-topo-edge-body = A real connection between two hosts: the thicker, the more bytes per second (log scale); the colour is its traffic class. It fades when the flow ends (FIN / RST or 15 s without a packet); the hosts stay.
legend-topo-idle-title = Idle host
legend-topo-idle-body = A host without packets for 30 s dims; its label says when it was last seen.
legend-topo-alert-title = Anomaly source
legend-topo-alert-body = Red with a pulsing ring: the device an anomaly's evidence names (the scanner, the ARP poisoner, the rogue DHCP server, the client of an unencrypted login, …), the same as the anomaly panel.
legend-topo-new-title = New device
legend-topo-new-body = A flashing yellow frame for 12 s: the Watcher saw a device it did not know.
legend-topo-returned-title = Back after an absence
legend-topo-returned-body = An orange ring: a known device came back after a long absence (the return notice).
legend-topo-layout-title = Fixed layout
legend-topo-layout-body = Places follow fixed rules (address order on the rings, groups placed by the hash of their key); when hosts are added, the others glide to their new place. Nothing moves at random.
legend-topo-labels-title = Labels
legend-topo-labels-body = Anomaly sources, new devices, the selected host, the gateway, subnets, switches and the largest groups first, then the busiest hosts and the most recently idle ones.
legend-topo-sampling-title = Sampling 1:N
legend-topo-sampling-body = With more than 4 096 hosts every N-th host (in a fixed order) is drawn; with more than 4 000 flows every N-th flow.

## Watcher: anomaly detectors (SPEC 2.7), their rules and evidence

w-arp-spoof = ARP spoofing
w-rogue-dhcp = rogue DHCP
w-rogue-ra = rogue router advertisement
w-llmnr-poison = name poisoning
w-mac-flood = MAC flood
w-syn-flood = SYN flood
w-rst-storm = RST storm
w-foreign-dns = foreign DNS
w-looks-like-dns-tunnel = looks like a DNS tunnel
w-password-unencrypted = password sent unencrypted
w-gateway-is-now = gateway now at
w-is-now = now at
w-answers = answers
w-arp-reply = reply to a request
w-arp-unsolicited-reply = unsolicited reply
w-arp-gratuitous = gratuitous announcement
w-arp-request = request
w-back-after = is back after
w-randomized-mac = randomized MAC
w-possibly = possibly
watch-det-port-scan = Port scan
watch-det-new-device = New device
watch-det-arp-spoof = ARP spoofing
watch-det-rogue-dhcp = Rogue DHCP server
watch-det-rogue-ra = Rogue IPv6 router advertisement
watch-det-llmnr-poison = LLMNR / NetBIOS / mDNS poisoning
watch-det-mac-flood = MAC flood
watch-det-syn-flood = SYN flood
watch-det-rst-storm = RST storm
watch-det-foreign-dns = Foreign DNS resolver
watch-det-dns-tunnel = Suspected DNS tunnel
watch-det-cleartext-login = Unencrypted login
watch-det-return = Device returned
watch-sev-info = info
watch-sev-warn = warning
watch-sev-alert = alert
watch-sev-notice = notice
watch-rule-port-scan = One address sent connection attempts (bare SYN) to many different ports of a target within a few seconds.
watch-rule-new-device = A network card that was not seen while Bitfrost learned the network (and is not in the list of known devices) sent at least two frames.
watch-rule-arp-gateway = A device claims the gateway's IP address with its own MAC while the real gateway is still active. Devices that believe it send their internet traffic through it (man in the middle).
watch-rule-arp-conflict = Two network cards claim the same IP address while the original owner is still active (an address conflict or ARP spoofing).
watch-rule-dhcp-rogue-server = A DHCP server that is neither configured nor the known one offers addresses. Devices that accept its offer get its gateway and DNS server.
watch-rule-dhcp-options-changed = The known DHCP server suddenly hands out a different gateway or DNS server than before.
watch-rule-ra-rogue-router = An unknown device announces itself as an IPv6 router. Devices may send their IPv6 traffic through it.
watch-rule-ra-spoofed = Someone sends router advertisements with the known router's address from a different MAC (with lifetime 0 this removes the real router).
watch-rule-ra-lifetime-zero = An unknown device sends a router advertisement with lifetime 0 that still carries a prefix or DNS servers: it configures devices without being their router.
watch-rule-ra-prefix-changed = The known IPv6 router announces a different prefix than before.
watch-rule-ra-rdnss-changed = The known IPv6 router announces a different DNS server than before.
watch-rule-name-owned-by-other = A host answers a name query (LLMNR, NetBIOS or mDNS) with its own address for a name that another host announced.
watch-rule-name-not-own = A host answers an LLMNR or NetBIOS query for a name that is not its own, with its own address (poisoning tools answer every question).
watch-rule-names-many = A host answers LLMNR or NetBIOS queries for several different names with its own address within a minute.
watch-rule-mac-flood = Far more new network cards appeared within one second than usual; this can overflow a switch's address table so that it sends traffic to every port.
watch-rule-syn-flood = A target receives far more connection attempts that are never completed (half-open SYN) per second than usual.
watch-rule-rst-storm = A target receives far more connection resets (RST) per second than usual.
watch-rule-foreign-dns = A device sends DNS queries to a resolver that is neither configured nor announced in the network (a hard-coded resolver, or DNS that bypasses the network's filter).
watch-rule-dns-tunnel = Looks like a DNS tunnel: within two minutes one client asked under one domain in at least three of four suspicious ways – many different names, long encoded-looking names, mostly TXT / NULL / CNAME questions, much data carried. No single sign is enough. Only plain DNS is seen, not DoH or DoT.
watch-rule-cleartext-login = A login was sent without encryption (FTP, POP3, IMAP, SMTP, Telnet or HTTP Basic): anyone on the path can read the password. Bitfrost only notes that a password was sent; it keeps neither the password nor the user name.
watch-rule-device-returned = A known device sent a frame again after it had been silent for longer than the set time (watch.return.absent_after, 2 hours by default). A known MAC reappearing after an absence can be a device back from outside the network or a cloned MAC.
watch-field-mac = MAC
watch-field-ip = IP address
watch-field-peak-rate = peak rate
watch-field-baseline = usual rate
watch-field-sample-mac = example MAC
watch-field-claimed-ip = claimed address
watch-field-claiming-mac = claimed by
watch-field-owner-mac = real owner
watch-field-victim-mac = sent to
watch-field-arp-message = ARP message
watch-field-server = server
watch-field-server-mac = server MAC
watch-field-router-option = offered gateway
watch-field-dns-option = offered DNS
watch-field-learned-router = known gateway
watch-field-learned-dns = known DNS
watch-field-trusted-server = known server
watch-field-offered-ip = offered address
watch-field-client-mac = client
watch-field-router = router
watch-field-router-mac = router MAC
watch-field-router-lifetime = router lifetime (s)
watch-field-prefix = prefix
watch-field-prefix-length = prefix length
watch-field-rdnss = DNS server (RDNSS)
watch-field-trusted-mac = known router MAC
watch-field-responder = responder
watch-field-responder-mac = responder MAC
watch-field-protocol = protocol
watch-field-asked-by = asked by
watch-field-name-owner = name belongs to
watch-field-own-name = its own name
watch-field-name = name
watch-field-target = target
watch-field-port = port
watch-field-sources = sources (approx.)
watch-field-device = device
watch-field-device-mac = device MAC
watch-field-resolver = resolver
watch-field-expected-resolver = expected resolver
watch-field-scanner = scanner
watch-field-scanner-mac = scanner MAC
watch-field-ports = ports
watch-field-window-s = window (s)
watch-field-client = client
watch-field-domain = domain
watch-field-unique-names = different names
watch-field-bytes = bytes carried
watch-field-encoded-names = encoded-looking names
watch-field-data-questions = TXT / NULL / CNAME questions
watch-field-away = away for
card-title-anomaly = Anomaly
card-anomaly = anomaly
card-detector = detector
card-severity = severity
card-rule = rule
card-seen = seen
card-seen-value = first { $first }, last { $last } (spans { $span })
card-anomaly-packets = packets
card-anomaly-packets-value = { $packets } packets, { $times ->
    [one] once
   *[other] { $times } times
  }
