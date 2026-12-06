# Security policy

Bitfrost parses untrusted network traffic, so parser bugs matter. Please
report a vulnerability privately to **martin@vorel.eu** rather than in a
public issue. Include the version (`bitfrost --version`), what you ran, and if
possible a pcap that triggers the problem (synthetic or scrubbed: no real
traffic of other people).

You can expect an answer within a week. Fixes go into the next release; the
changelog credits the reporter unless you prefer otherwise.

Supported: the latest release only (Bitfrost is a beta).

## What Bitfrost does with privileges

Live capture needs `CAP_NET_RAW` (and `CAP_NET_ADMIN` for promiscuous mode).
The `.deb` and `.rpm` packages grant them to `/usr/bin/bitfrost` with
`setcap`; Bitfrost never needs root. It never sends a packet and never
blocks traffic. Nothing is written to disk except files you ask for
(screenshots, snapshots, WAV renders).
