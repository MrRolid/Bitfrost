#!/usr/bin/env python3
"""Convert a DB-IP "IP to ASN Lite" CSV snapshot into assets/asn/asn.bin.

Usage:
    python3 -I tools/asn/build.py dbip-asn-lite-YYYY-MM.csv.gz assets/asn/asn.bin

The CSV (https://db-ip.com/db/download/ip-to-asn-lite, CC BY 4.0, attribution
to DB-IP.com required) has rows `start,end,asn,organisation` for IPv4 and
IPv6. The output is zlib-compressed:

    magic  b"BFASN1\\n"
    date   varint length + UTF-8 ("2026-12")
    names  varint count, then per AS: varint asn, varint length + UTF-8 name
    v4     varint count, then per range: varint gap (start - previous end - 1),
           varint (end - start), varint index into names
    v6     the same with 128-bit values

Adjacent ranges of the same AS are merged. Only the standard library.
"""
import csv, gzip, io, ipaddress, re, sys, zlib


def varint(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def text(s: str) -> bytes:
    b = s.encode("utf-8")
    return varint(len(b)) + b


def main(src: str, dst: str) -> None:
    m = re.search(r"(\d{4}-\d{2})", src)
    date = m.group(1) if m else "unknown"
    names: dict[int, str] = {}
    v4: list[tuple[int, int, int]] = []
    v6: list[tuple[int, int, int]] = []
    with gzip.open(src, "rt", encoding="utf-8", newline="") as f:
        for row in csv.reader(f):
            if len(row) < 4:
                continue
            a, b = ipaddress.ip_address(row[0]), ipaddress.ip_address(row[1])
            asn = int(row[2])
            if asn == 0:
                continue
            names.setdefault(asn, row[3].strip())
            (v4 if a.version == 4 else v6).append((int(a), int(b), asn))
    order = sorted(names)
    index = {asn: i for i, asn in enumerate(order)}
    out = io.BytesIO()
    out.write(b"BFASN1\n")
    out.write(text(date))
    out.write(varint(len(order)))
    for asn in order:
        out.write(varint(asn))
        out.write(text(names[asn]))
    for table in (v4, v6):
        table.sort()
        merged: list[list[int]] = []
        for a, b, asn in table:
            if merged and merged[-1][2] == asn and merged[-1][1] + 1 >= a:
                merged[-1][1] = max(merged[-1][1], b)
            elif merged and a <= merged[-1][1]:
                continue  # overlapping row: keep the first
            else:
                merged.append([a, b, asn])
        out.write(varint(len(merged)))
        prev = -1
        for a, b, asn in merged:
            out.write(varint(a - prev - 1))
            out.write(varint(b - a))
            out.write(varint(index[asn]))
            prev = b
        print(f"{len(merged)} ranges", file=sys.stderr)
    data = zlib.compress(out.getvalue(), 9)
    with open(dst, "wb") as f:
        f.write(data)
    print(f"{date}: {len(order)} AS, {len(data)} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
