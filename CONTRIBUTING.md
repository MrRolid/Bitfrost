# Contributing

Thank you for your interest. Bitfrost is licensed GPL-3.0-only; by sending a
contribution you agree to license it under the same terms.

## Clean-room rule

Write everything yourself from public specifications (RFCs, protocol
documentation) and your own observations. Do **not** copy or translate code,
rules, signatures, fingerprint databases or artwork from other projects
unless their licence is GPL-3.0 compatible and the origin is recorded in
`THIRD_PARTY_LICENSES`. In particular:

- JA4 (TLS client) is BSD-3-Clause and is used. The other JA4+ fingerprints
  (JA4S, JA4H, JA4X, JA4SSH, JA4T, ...) are under the FoxIO License 1.1,
  which is not GPL compatible: do not implement them.
- No IDS rule sets (Snort, Suricata, Zeek scripts) and no vendor databases
  beyond the OUI excerpt already in the tree.
- Do not look at the source of a project with an incompatible licence while
  implementing the same feature here.

## Truthfulness

Everything on screen must come from data (SPEC 3.0, SCENES 0.1). Demos
stage packets, never verdicts: an anomaly is shown only when a detector
found it in packets.

## Test data

Only synthetic captures (`bitfrost gen-pcap`, `pktgen`) or the documentation
address ranges (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24,
2001:db8::/32) and `.example` names. Never commit real traffic, real
addresses, host names or MAC addresses of real networks.

## Before a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

The GPU tests run on any Vulkan driver, including lavapipe (software).
Repository text is English. UI strings live in `assets/i18n/*.ftl`; add new
ids to all six files and list them in `assets/i18n/REVIEW.md`.
