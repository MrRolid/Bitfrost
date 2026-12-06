# IP-to-ASN snapshot

`asn.bin` is compiled into Bitfrost (`crates/bitfrost-core/src/asn.rs`) and
groups Internet hosts by provider on the topology map (scene 8, key `O`).

- Source: DB-IP "IP to ASN Lite", <https://db-ip.com/db/download/ip-to-asn-lite>
- Licence: Creative Commons Attribution 4.0 International (CC BY 4.0).
  Attribution: **IP to ASN data: DB-IP.com**. Shown in the legend, the README
  and `THIRD_PARTY_LICENSES`.
- Snapshot: **2026-12** (83 557 AS, 413 112 IPv4 and 76 746 IPv6 ranges after
  merging, 2.5 MB compressed).

## Refreshing

DB-IP publishes a new Lite file at the start of every month.

```sh
mkdir -p /tmp/dbip && cd /tmp/dbip
curl -LO https://download.db-ip.com/free/dbip-asn-lite-YYYY-MM.csv.gz
cd -   # back to the repository root
python3 -I tools/asn/build.py /tmp/dbip/dbip-asn-lite-YYYY-MM.csv.gz assets/asn/asn.bin
cargo test -p bitfrost-core asn
```

The converter takes the snapshot month from the file name. Then update the
month here, in the legend text `legend-topo-provider-body` of every language
in `assets/i18n/` and in the README, and note it in the CHANGELOG.

Format (zlib-compressed): magic `BFASN1\n`, the month, the AS names, then the
IPv4 and IPv6 ranges as varint gaps and lengths with an index into the names;
see `tools/asn/build.py`.
