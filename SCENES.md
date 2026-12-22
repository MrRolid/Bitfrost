# Bitfrost – catalog of 3D scenes

Supplement to SPEC.md, chapter 3.3. Describes additional display modes beyond
Rain, Skyline, Tunnel, Bytemap, Orbit and Air. All scenes, the audio and the
existing code are bound by the truthfulness principle from chapter 0.1: a show,
yes, but only by highlighting what is actually happening, nothing just for looks.

Notation:
- **Effort:** S = up to one day of agent work, M = 1-2 days, L = more.
- **Priority:** 1 = take first, 2 = afterwards, 3 = only if there is appetite left.
- **Data:** what the probe already sends (Event, StringEvent, FlowRecord) and what
  needs to be added.

A live preview of nine selected scenes (Three.js, synthetic data) exists as a
standalone web page. It serves only to approve the idea and the mood, not as a
1:1 template for the implementation.

---

## 0.1 Truthfulness principle (binding)

Bitfrost is meant to be a show, but every effect must highlight something that
really happened in the data. Nothing may appear, move or flash just because it
looks good.

1. **Object = entity.** Every visible object is a flow, host, packet, I/O
   operation, name or device. No decorative particles, dust, starry
   background, ambient waves or filling of empty space.
2. **Change = data.** Every motion, speed, size, brightness, color, flash and
   shape is bound to a quantity and listed in the legend. When there is no
   data, the scene calms down and stands still. Stillness is information
   ("nothing is happening"), not an error.
3. **Motion proportional to activity.** An idle host does not orbit, an idle
   disk does not spin, an idle flow does not fly. The only exception is the
   time axis where time is an axis of the scene (Waterfall, Strata): time
   always flows.
4. **No randomness in the image.** Random numbers must not influence the
   creation, motion or appearance of anything. Where objects need to be told
   apart (position, angle, rotation), a hash of the identity (flow_id, IP, MAC,
   name) is used: the same flow always looks the same and sits in the same
   place. Noise is allowed only as audio material (hi-hat timbre), not as a
   decision about what happens.
5. **Honest sampling.** When there is more data than can be drawn, every N-th
   item is drawn deterministically (not a random selection) and the HUD shows
   the ratio, e.g. "shown 1:40". With little data nothing extra is drawn in.
6. **Interpolation yes, invention no.** A smooth transition between two real
   states is fine. Extrapolation, faked activity and "keep-alive"
   animations are not.
7. **Highlighting only as a reaction.** A flash, pulse, extra bloom, glitch,
   camera shake and sound are reactions to a real event, and their strength
   corresponds to its size or significance (anomaly > new flow > packet).
8. **The image style is static.** Bloom, scanlines, vignetting and CRT curvature
   are allowed as a look, but must not move on their own (no scrolling noise,
   grain or screen flicker without data).
9. **The camera is presentation.** The autopilot may slowly circle the camera,
   but pronounced moves (zoom-in, cut, kill-cam) only on a real event.
   Automatic framing (rc5) fits the bounding box of the current content into
   the panel and glides only when that box changes; then it stops (it never
   drifts on its own, so the silence test holds).
10. **Demo is labeled.** The synthetic generator is allowed only as a source
    with a visible DEMO label in the HUD. Demo-only data (the fictional
    providers of the documentation ranges, rc5) is marked as demo data
    wherever it is shown. The launcher menu's background is the running
    source (real or demo), dimmed and blurred, never a decorative animation.
    Quality presets change how much of the real data is drawn and how
    sharply, never add an effect without data.
11. **Traceability.** Clicking an object (info card 7.3) shows which events it
    was created from. Whatever cannot be traced has no business on the screen.

### Silence test (mandatory for every scene and sound)

- Input without events (empty replay or demo with traffic 0): after the
  reverb tails have died out (max 10 s, fade-out per the legend), two frames
  with a locked camera must be pixel-identical. Exception: the time-axis shift
  in scenes where time is an axis.
- The same input twice in a row must produce the same image (determinism).
- `audio-render` from an empty input: apart from the cricket (which means
  "silence") nothing may sound.

### Findings in the existing code (state after M5)

| Location | What it does now | How to fix it |
|---|---|---|
| `rain.wgsl`, FLICKER flag | glyphs of encrypted drops change randomly over time | a glyph changes only when a new packet of the flow arrives (its bytes overwrite the glyphs), otherwise it stays still |
| `rain.rs`, drop spawn | speed +-15 %, trail length, brightness and start in mid-screen (28 %) random | speed from throughput, trail from packet count, brightness from volume, start always at the top; flows distinguished only by the flow_id hash |
| `rain.rs`, text drop | speed 8-11.5 and start random | speed and start from text length and flow hash |
| `rain.rs`, `free_column` | random column selection | column from the flow_id hash, if occupied a deterministic search for the next free one |
| `rain.rs`, ARP wave | random amplitude and phase | amplitude from the number of broadcasts in the last second, phase from the sender hash |
| `rain.rs`, ICMP ring | random position and drift | position from the hash of the IP pair, size from packet length, echo request and reply distinguished |
| `rain.rs`, shapes | 6 % random selection, random rotation and spin | every N-th packet with the ratio in the HUD, rotation from the flow hash, spin proportional to the flow's pps |
| `rain.rs`, FIN/RST sparks | 14/22 sparks, random angles and speeds | spark count from the flow's packet count (log), speed from volume, angles evenly spaced from an angle derived from the hash |
| `rain.rs`, VPN hexagon | random drift and rotation | from the flow hash |
| audio, `synth.rs` | chord changes every two bars regardless of the data | chord according to activity (dominant class or strongest flow), changes only when that changes |

All findings in this table were fixed in M3a.

---

## 0. Common foundation for all scenes

- Trait `Scene` in `bitfrost-view`: `update(dt, &FrameInput)`, `draw(&mut Pass)`,
  `legend() -> &[LegendItem]`, `on_click(ray) -> Option<FlowId>`,
  `camera_hint()` (default position and autopilot path).
- `FrameInput` is shared by all scenes: new Events of this frame, new strings,
  the FlowRecord map, per-flow aggregates (pps, bytes, age), per-peer
  aggregates (hosts), per-class aggregates. Scenes compute nothing twice.
- Camera: shared orbit (mouse drag, wheel), autopilot path per scene.
- Labels in 3D via the same SDF atlas as the HUD (billboard), max N per scene.
- Privacy applies everywhere: level 2 hides IPs, names and files in 3D labels too.
- Every scene has a budget: max 200k instances, GPU < 4 ms at 1080p on an iGPU.

### New data the scenes need (summary)

| Data | Where it is produced | Who wants it |
|---|---|---|
| Flow RTT from the TCP handshake (SYN -> SYN-ACK) and for QUIC from Initial/Handshake | flow table in the probe, new field in FlowRecord | Planetarium, Sonar |
| Payload sample longer than 8 B for selected flows (e.g. 64 B, rate limited) | new "PayloadSample" channel | Trigram cube, Bytemap |
| Device vendor by MAC (OUI) | offline IEEE OUI table in assets | Topology map |
| Known devices across runs (MAC, first / last seen, vendor, names) | live capture state file per interface (since v0.10.0-rc2) | Topology map |
| Switches (LLDP / CDP / STP announcements) | new parsers in the probe | Topology map |
| Organization by IP (ASN) | offline IP-to-ASN table, GPL-compatible licence (e.g. DB-IP Lite ASN, CC BY 4.0, terms to be checked) | Topology map |
| Owner by DNS / SNI suffix | curated suffix-to-organization table | Topology map |
| DNS name hierarchy | already there (StringEvent DNS), just needs parsing | Yggdrasil, Constellation |
| History of the last N minutes (event ring buffer) | viewer | Strata, Time machine |
| Country by IP (optional) | offline DB-IP Lite (CC BY 4.0) | Globe |

---

## 1. Cosmos

### 1.1 Planetarium – S/M, priority 1

- **Metaphor:** our LAN is the sun, remote hosts are planets on their
  orbits.
- **Mapping:**
  - orbit radius = RTT (logarithmic), nearby servers in the Czech Republic orbit
    closely, the other side of the world far away,
  - planet size = data volume over the last minute,
  - motion along the orbit = transferred data: the planet advances along the
    orbit in proportion to bytes, an idle host stands still,
  - sun brightness = total LAN throughput,
  - color = dominant traffic class, encrypted hosts have an icy ring,
  - moons = active flows to the given host (ports), moon orbital speed =
    the flow's pps,
  - packets = comets between the sun and the planet, direction according to
    the traffic direction,
  - new host = a planet forms from a dust disk, a silenced host fades out,
  - scanner = a rogue body that flies through the system dragging red comets.
- **What for:** at first glance you can see who is heavy and who is far away.
  A high RTT for a host that is supposed to be in Prague is visible immediately.
- **Sound:** each planet has its own tone according to its radius (closer =
  higher), played on its packets.
- **Technique:** instanced spheres and rings, comets as particles in a compute
  shader with a Bezier path, orbits as thin lines (SDF line).
- **Data:** FlowRecord + **new RTT**.

### 1.2 Flow galaxy – M, priority 2

- **Metaphor:** every flow is a star. It is born in the galactic core and, as
  it ages, travels outward along a spiral arm.
- **Mapping:** arm = L7 class, brightness = throughput, distance from the core =
  flow age. FIN = the star fades, RST = a short supernova, a long SSH connection
  = a stable bright star far out on the edge.
- **What for:** the distribution of connection lifetimes. Thousands of short
  flows (scanning, a badly written application) produce an overcrowded core.
- **Truthfulness:** the galaxy does not rotate on its own; star movement is
  only their aging.
- **Technique:** particles in a compute shader, logarithmic spiral, bloom.
- **Data:** existing.

### 1.3 DNS constellation – M, priority 2

- **Metaphor:** we are inside the celestial sphere. Every domain is a star at a
  fixed place (position from the name hash), a query lights it up.
- **Mapping:** a host that queries several domains in a row draws constellation
  lines between them. After a few hours, constellations of habits emerge
  ("Office 365 constellation", "Updates constellation"). An unknown domain
  (seen for the first time) flashes in a different color. Stars do not
  twinkle on their own, brightness comes only from queries.
- **What for:** a long-term picture of where the network goes, and new domains
  are visible immediately.
- **Technique:** points on a sphere, lines with slow fade-out, camera inside.
- **Data:** StringEvent DNS + FlowRecord (who asked).

### 1.4 Globe – M, priority 3

- The classic: wireframe Earth, arcs to the peers' countries, packets along the
  arcs. Requires offline GeoIP (DB-IP Lite, CC BY 4.0, monthly updates). It is
  impressive but overused, hence priority 3.

---

## 2. Science and measurement

### 2.1 Collision detector – M, priority 1

- **Metaphor:** an event display from a particle accelerator. Every new
  connection is a collision in the center of the detector.
- **Mapping:**
  - every track is one real packet of the flow (the first packets of the
    connection, every N-th for long flows), the tracks of one connection form a
    "jet" around an angle derived from the flow hash,
  - curvature: direction = packet direction (toward us / away from us), radius
    of curvature = its actual size (large ones fly straight, small ones curl
    into a loop),
  - track color = class,
  - the calorimeter (a ring of towers around) collects energy by port and grows,
  - detector layers correspond to network layers (inner tracking chamber
    L2/L3, calorimeter L4, muon chambers L7),
  - a TRIGGER label on interesting events: new SNI, new file, anomaly.
- **What for:** a new connection is instantly visible as an event, not as noise.
- **Sound:** Geiger clicking according to the number of new connections, a deep
  hit on a large collision.
- **Technique:** helices computed in a compute shader, progressive drawing
  (draw range), instanced towers.
- **Data:** existing.

### 2.2 Trigram cube – S, priority 1

- **Metaphor:** a cryptanalytic view of content. Every triple of consecutive
  payload bytes (a, b, c) is a point in a 256 x 256 x 256 cube.
- **Mapping:**
  - encrypted traffic fills the cube with a uniform fog,
  - text forms a dense cluster in the sub-cube of printable characters 0x20-0x7E,
  - binary structures make planes and lines, zeros and padding a dot in the
    corner (0,0,0),
  - compressed data is almost uniform, but with faint structures,
  - filter: all / text only / encrypted only / compressed only / a single flow
    (click on a flow in another scene).
- **Reading aids (v0.10.0-rc4):** the position stays the value of three
  consecutive bytes, so the corners carry no topology. Framed regions with
  captions ("ASCII text" 0x20-0x7E, "zero / low bytes" below 0x20, "uniform
  fog = encrypted or compressed"); the point colour is the origin of the
  sampled packet (LAN unicast, multicast / broadcast, Internet, unknown when
  there is no flow record); a live caption interprets the last second from the
  probe's payload classes with numbers ("88 % uniform: mostly encrypted · 7 %
  text", "mostly" from 60 %, else "mixed"); key D splits the view into a LAN
  cube (unicast and multicast) and an Internet cube, each with its caption.
- **What for:** the nerdiest thing that can be shown, and at the same time an
  honest demonstration of why entropy distinguishes encrypted data from text.
  Inspiration: the Veles tool.
- **Technique:** ring buffer of points (500k) in a storage buffer, additive
  rendering, slow fade-out.
- **Data:** **new PayloadSample channel** (64 B, rate limited) or the existing
  8 B from the sample (worse, but works right away).

### 2.3 Galton board – S, priority 2

- **Metaphor:** packets are balls that fall through pegs into bins.
- **Mapping:**
  - the ball's path through the pegs = 12 bits from the packet payload (0 left,
    1 right), no randomness: encrypted data spreads into a regular bell, text
    sticks to one side (the top bit of ASCII is 0), zeros and padding fall all
    the way to the left. The board is thus a live randomness test of the content,
  - a sorter below the pegs sends the ball to a bin according to packet size
    (log scale), so a histogram is built live: a peak at 66 B (ACK), at 1514 B
    (full MTU), DNS around 100 B,
  - ball color = class, bins slowly drain, so the histogram is
    "now".
- **What for:** to see the composition of traffic and changes (suddenly only
  small packets = flood or scanning).
- **Technique:** balls as particles with a path from payload bits, the sorter as
  a horizontal move into a bin, instanced pegs.
- **Data:** payload sample (8 B is enough for 12 bits) + length.

### 2.4 Oscilloscope – S, priority 3

- Lissajous figures on green phosphor: x = incoming rate, y = outgoing,
  trace with afterglow. Symmetric traffic draws ellipses, a download a line.
  More of a small add-on in a HUD corner than a full scene.

---

## 3. Landscape and nature

### 3.1 Waterfall (3D spectrogram) – S, priority 1

- **Metaphor:** like the waterfall display of a software-defined radio, only in
  3D. The terrain scrolls toward the viewer.
- **Mapping:** X axis = port (well-known services have fixed lanes, others a
  hash), Z axis = time, height = traffic, color = class.
- **What for (genuinely useful):**
  - a port scan is visible as a diagonal ridge across the entire width,
  - regular backups as regular hills,
  - a beacon (malware, but also monitoring) as a perfectly regular row of dots,
    which is hard to find in numbers but here it jumps out at you.
- **Technique:** height map as a texture shifted row by row (ring), a mesh
  with displacement in the vertex shader, wireframe or solid look.
- **Data:** existing.

### 3.2 Strata (geological layers) – S, priority 2

- **Metaphor:** every minute deposits one layer of rock.
- **Mapping:** layer thickness = volume, colored bands inside the layer = class
  ratio, fossils = notable events (anomaly, new device, first connection to a
  new country). The camera floats along the cliff and can go back into the past.
- **What for:** in the morning at the office you can see what happened during
  the night (backup at 2:00, updates at 3:00, something weird at 4:12).
- **Technique:** instanced boxes, history from the ring buffer (24 h by minutes
  is only 1,440 layers).
- **Data:** **history** in the viewer (per-minute aggregation, also to a file so
  it survives a restart).

### 3.3 Yggdrasil (DNS tree) – M, priority 1

- **Metaphor:** the world tree. The root is the resolver, the branches are TLDs
  (.cz, .com, .org, .local), domains grow out of them and subdomains out of
  those as leaves.
- **Mapping:** a query sends a light pulse from the root to the leaf, the leaf
  lights up. Frequently queried domains have large leaves, unused leaves turn
  yellow and fall off. CDN domains with dozens of subdomains form dense crowns.
- **What for:** a live map of where the network asks. An unknown new branch
  (new TLD, strange domain) is visible immediately.
- **Sound:** pulse to a leaf = a bell, pitch according to depth in the tree.
- **Technique:** L-system for layout, branches as curves (SDF tube or
  lines), pulses as particles along the curve.
- **Anomaly:** the branch of a suspected DNS tunnel is red and names the client,
  only from the Watcher's evidence and for 60 s after its last note.
- **Data:** StringEvent DNS (parsed into labels).

### 3.4 Storm – M, priority 2

- **Metaphor:** the network as weather. Hosts are clouds, traffic is rain, RST
  storms and anomalies are lightning with thunder, the share of encryption is
  fog, the prevailing traffic direction is the wind direction. Clouds do not
  move on their own, only with wind from the data; without traffic the sky is
  clear and windless.
- **What for:** in the spirit of the Peep tool: the network's "weather" can be
  sensed from the corner of the eye and by ear, without reading numbers.
- **Sound:** rain (noise according to pps), thunder delayed after the lightning.
- **Technique:** volumetric clouds via noise in a shader (cheap variant:
  billboards), rain particles.

### 3.5 Ocean with sonar – M, priority 2

- **Metaphor:** a calm surface, every packet is a drop that makes ripples. No
  waves "just because": without traffic the surface is like a mirror.
- **Mapping:** encrypted water is dark, plaintext glows. A sonar below the
  surface sweeps around and shows hosts as shapes at depth = RTT. Large long
  transfers are whales, DNS is plankton.
- **Technique:** wave equation on a height map in a compute shader (two
  ping-pong textures), sonar as a polar scan.
- **Data:** existing + RTT.

### 3.6 Flocks – S/M, priority 1

- **Metaphor:** every active flow is a bird. Flows of the same class form a flock.
- **Mapping:** flight speed = current pps of the flow (an idle flow hovers in
  place), flocks have a "nest" according to class,
  a new flow takes off from the LAN in the middle, a terminated one sinks and
  disappears. An anomaly is a predator (red), from which the flocks scatter.
- **What for:** a beautiful and understandable "mood" of the network, good for
  night-time traffic.
- **Technique:** boids in a compute shader with a neighbor grid (10k birds with
  no problem), instanced arrows.
- **Data:** existing.

---

## 4. City and machines

### 4.1 Light trails – M, priority 2

- An improved Skyline: hosts are towers on a grid, flows are points of light
  that travel along the grid between towers and leave a fading trail behind.
  Grid lane = port. Traffic densification is visible as a traffic jam.

### 4.2 Pneumatic tube mail – M, priority 3

- Packets as capsules in transparent tubes between nodes (station -> gateway ->
  internet), switches at the router, queues in the tubes under high load.
  Playful, steampunk. Good for a mirrored port on the backbone, where more
  stations are visible.

### 4.3 Topology map (holographic table, network inventory) – M/L, priority 1 – **built in v0.10.0-rc4 (scene 8)**

It extends the earlier "Holographic table" (a hologram of the LAN on a
crisis-room table) into a map of everything the capture has seen, on both
sides of the gateway.

Built in rc4: persistent hosts with "last seen", subnet rings around the
gateway (the MAC that carries the Internet traffic), switches from LLDP / CDP /
STP announcements, names from the user / mDNS / DHCP / OUI vendor, Internet
groups by provider (bundled DB-IP IP to ASN Lite snapshot, CC BY 4.0), owner
(curated suffix table, `bitfrost-core/src/orgs.rs`) and TLD with an "unknown"
group, flow edges (log thickness, class colour, multicast dashed, fading),
the anomaly culprit in red, a flashing frame for a new device, an orange ring
for a returning one, a deterministic layout that glides when the set changes.
Not yet: persisting the map to disk, icon types per device class, the
scanline hologram shader.

- **Metaphor:** a table in a crisis room with a hologram of the network from
  above: the LAN on one half, the Internet on the other, the gateway between
  them.
- **Persistence – nothing vanishes:** every host ever seen stays on the map as
  a persistent object. An idle host dims and shows "last seen <time>"; it
  never disappears because it went quiet. Optionally the map is persisted
  like the known devices (`~/.local/state/bitfrost/`, per interface, live
  capture only; demo and replay keep no state).
- **LAN side:**
  - grouped by subnet, the gateway as the hub of its subnet;
  - switches appear only when they announce themselves (LLDP, CDP, STP
    BPDUs) – never inferred from traffic patterns;
  - a device is named by its mDNS / DHCP host name, else by its OUI vendor,
    else by its address; its icon type (printer, phone, NAS, TV, router, PC)
    only from an announced service (mDNS service type, DHCP vendor class) or
    the OUI vendor;
  - a new device (Watcher NewDevice) pops up with a flashing frame.
- **Internet side:** remote hosts grouped by a key that cycles (one key
  press) through:
  - **provider / organization:** the ASN and its name from an offline
    IP-to-ASN table with a GPL-compatible licence (candidate: DB-IP Lite ASN,
    CC BY 4.0, attribution required – terms to be checked before it is
    bundled);
  - **owner:** by the DNS name / TLS SNI suffix through a curated
    suffix-to-organization table (e.g. `*.googlevideo.com` → Google);
  - **TLD:** `.cz`, `.com`, `.eu`, ...
- **Unknown stays unknown:** anything without a data source for the current
  grouping key goes to an "unknown" group; a group is never guessed.
- **Edges:** real flows only, thickness from their throughput (log scale),
  colour by class; an edge fades when its flow ends, the hosts stay.
- **What for:** the most practical scene for a backbone mirror – a live
  inventory and "who talks to which organization".
- **Technique:** procedural low-poly icons, a deterministic layout (subnet
  rings around the gateway, groups on the Internet side placed by key
  hash, no random force jitter), scanline hologram shader.
- **Data:** OUI table, ARP / DHCP / mDNS / NetBIOS names (already there),
  LLDP / CDP / STP parsing (new), offline IP-to-ASN table (new, licence to be
  checked), curated suffix-to-organization table (new), the known-devices
  state (since v0.10.0-rc2).

### 4.4 Control room – L, priority 2

- **Metaphor:** a 3D room with a row of old CRT monitors and a curved wall of
  screens. Each screen runs one of the scenes (render to texture), the camera
  slowly travels along the wall and, on an anomaly, zooms in on the
  corresponding screen.
- **What for:** a "wow" mode for the office: it looks like a mission control
  center, but every screen shows real data.
- **Technique:** render-to-texture for each panel (we already have panels from
  M3), CRT shader with curvature and reflections. Reflections and curvature are
  static, no screen noise or flicker without data.

---

## 5. Disks

### 5.1 Turntable and CD – S/M, priority 1

- **Metaphor:** an HDD is a vinyl record, NVMe is a CD.
- **Mapping:**
  - the LBA is the spiral groove (from the edge to the center),
  - a read lights the groove up blue, a write "engraves" it orange, the groove's
    heat slowly cools down (heatmap),
  - on the record, the tonearm smoothly follows sequential I/O and on random
    I/O it jerks and jumps (visualization of seeks, inspired by seekwatcher),
  - on the CD there is a laser beam instead of the tonearm,
  - rotation speed = IOPS of the given disk, an idle disk stops (like a
    spun-down HDD),
  - top processes in the middle on the label.
- **Sound:** soft crackling according to seeks, sequential reads produce a
  continuous tone.
- **Technique:** points on the spiral as a heat storage buffer, the tonearm as
  two segments with a spring (lag).
- **Data:** disk eBPF from M4.

### 5.2 Honeycomb – M, priority 2

- **Metaphor:** a beehive. LBAs laid out on a hexagonal honeycomb (Hilbert
  order, so that neighboring blocks are next to each other).
- **Mapping:** a write fills cells with honey (amber), a read briefly lights a
  cell up, TRIM/discard empties cells. Processes are bees that fly from the
  hive entrance (process name) to the cells.
- **Technique:** instanced hexagons, bees as particles with targets.

### 5.3 File Tetris – S, priority 3

- Every file being written (VFS from M4) drops as a block into the shaft of its
  process, block size according to file size, color according to entropy
  (text / compressed / encrypted). fsync clears a row. Playful, understandable,
  good for copying large folders.

---

## 6. WiFi

### 6.1 Radar – S, priority 2

- A circular radar: devices as echoes at a distance according to RSSI, angle
  according to channel (sectors) and MAC hash (we do not know the real
  direction and the legend must say so). The beam does not sweep blindly: it
  shows the sector of the channel the adapter is currently listening on
  (channel hopping in monitor mode), so you can see what we are hearing right
  now and what not. Beacons pulse, probe requests are pale ghosts with the name
  of the network being searched for, a deauth flood is interference across the
  entire radar.

---

## 7. Cross-cutting features (apply to all scenes)

### 7.1 Bullet time – S, priority 1

- The space bar freezes time and the camera slowly rotates around the frozen
  moment, like in the movie. Data keeps flowing into the counters and the ring
  buffer, after unfreezing the scene catches up. The cheapest effect with the
  biggest response, and it is truthful: it shows a real moment.

### 7.2 Camera director – M, priority 1

- The autopilot not only alternates scenes but cuts according to activity: new
  device, anomaly, huge transfer. It moves the camera onto the object, shows the
  info card, and pulls away after a few seconds. "Kill-cam": after an anomaly,
  a short slow-motion replay of the last 10 s.
- Built in kiosk mode (v0.11.0-rc1 scene rotation, v0.11.0-rc2 director
  camera): the camera follows only the source of an anomaly, a new device or
  the busiest flow, holds each at least 12 s, otherwise rests still on the
  overview; the HUD says what it follows. Info card and kill-cam are not
  built.

### 7.3 Info card on click – S, priority 1

- Click on any object in any scene: protocol, peer, name, volume, age, RTT,
  class, entropy. The same card everywhere (FlowId from `on_click`).

### 7.4 Time machine – M, priority 2

- Ring buffer of events of the last N minutes (configurable, default 15 min).
  Slider or wheel with a modifier key: rewind, slow down, speed up.
  Every scene can be replayed from history just like from a pcap replay.

### 7.5 Transitions between scenes – S, priority 2

- Switching scenes as a fly-over: every flow smoothly moves from its position in
  the old scene to its position in the new scene. No extra particles are
  created, only existing objects move (color, label), so the eye follows them
  through the transition.

### 7.6 Panorama across multiple monitors – M, priority 2

- One scene across 2-3 monitors with correctly offset frusta of a single camera
  (not a stretched image). Ideal for Planetarium, Waterfall and Control room.

### 7.7 Day and night – S, priority 3

- Palette and brightness according to local time. At night muted colors and
  slower motion (screensaver), in the morning a "wake-up" with a recap of the
  night (Strata).
- Built in kiosk mode (v0.11.0-rc2) as quiet hours: brightness and muted
  sound only (screen care, in the legend as such); an anomaly lifts the
  brightness for its hold. Palette, slower motion and the morning recap are
  not built (slower motion would bend 0.1/3).

### 7.8 Sound palettes per scene – S, priority 2

- Each scene can switch the sound palette from M5: Storm = rain and thunder,
  Ocean = waves and sonar, Detector = Geiger, Turntable = crackling, Flocks =
  birds (like Peep). Musical mode (pentatonic) remains the default.

### 7.9 Video recording – S, priority 2

- A key or the `--record out.mp4` switch: frames from the renderer piped into
  ffmpeg (if present on the system), including audio. A finished clip for
  social networks without screen recording. Privacy: force level 2 while
  recording unless explicitly told otherwise.

### 7.10 Crazy ideas for later

- VR via OpenXR: walk through the Planetarium or stand beneath Yggdrasil.
- Projection onto a wall (high resolution, corner calibration).
- "Game": Logstalgia-style pong, where the paddles are servers and the balls
  are requests.
- Kaleidoscope for night mode: a symmetric mandala made only from data (each
  segment is a flow), stands still without traffic.

---

## 8. Recommended order

| Step | Content | Why |
|---|---|---|
| M3a | truthfulness principle 0.1: fixes of findings in the existing code + silence test | the foundation all further scenes stand on |
| M3 (modified) | panels and layouts per SPEC + Bullet time + Info card + Trigram cube + Waterfall | quick, impressive and immediately useful; panels are the foundation for the Control room |
| M3b | Planetarium (+ RTT in the probe) + Yggdrasil + Collision detector + Flocks | the four strongest "wow" scenes |
| M4 | disks (eBPF) + Turntable/CD + Honeycomb | disk data and its two best scenes |
| next (after the public release) | Topology map (4.3) | the first scene after going public: a persistent inventory of both sides of the gateway |
| M6+ | Strata (history), Director, Time machine | for the backbone mirror and the office |
| later | Control room, Galaxy, Constellation, Storm, Ocean, Radar, others | as appetite allows |

The original Skyline and Tunnel scenes from SPEC 3.3 remain. If there is no time
left for them, Waterfall and Light trails will replace them in terms of content.
