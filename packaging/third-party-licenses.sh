#!/usr/bin/env bash
# Regenerates THIRD_PARTY_LICENSES at the repository root:
#   1. Rust crates of the Linux and Windows builds (cargo-about, about.toml +
#      about.hbs),
#   2. the fonts embedded in the binary (assets/fonts),
#   3. the IEEE OUI excerpt embedded in crates/bitfrost-core/src/oui.rs,
#   4. the DB-IP IP-to-ASN snapshot embedded from assets/asn/asn.bin.
# Needs cargo-about (`cargo install --locked cargo-about`).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/THIRD_PARTY_LICENSES"
cd "$root"

cargo about generate --fail about.hbs -o "$out.tmp"

{
    cat "$out.tmp"
    cat <<'EOF'
================================================================================
BUNDLED FONTS
================================================================================

The binary embeds two unmodified font files (assets/fonts). Both are licensed
under the SIL Open Font License, Version 1.1, which explicitly allows bundling
and embedding the fonts in software under any licence; the fonts themselves
stay under the OFL.

--------------------------------------------------------------------------------
M PLUS 1 Code Medium, version 1.100 (assets/fonts/MPLUS1Code-Medium.ttf)
Copyright 2021 The M+ FONTS Project Authors (https://github.com/coz-m/MPLUS_FONTS)
Source: https://github.com/coz-m/MPLUS_FONTS
Licence: SIL Open Font License, Version 1.1 (full text below)

EOF
    cat assets/fonts/OFL-MPLUS1Code.txt
    cat <<'EOF'

--------------------------------------------------------------------------------
Noto Sans SC Regular, version 2.004 (assets/fonts/NotoSansSC-Regular.otf)
Copyright 2014-2021 Adobe (http://www.adobe.com/).
Noto is a trademark of Google Inc.
Source: https://github.com/notofonts/noto-cjk (Sans/SubsetOTF/SC)
Licence: SIL Open Font License, Version 1.1 (full text below)

EOF
    cat assets/fonts/OFL-NotoSansSC.txt
    cat <<'EOF'

================================================================================
IEEE OUI REGISTRY EXCERPT
================================================================================

crates/bitfrost-core/src/oui.rs contains a hand-picked list of about thirty
24-bit Organizationally Unique Identifiers (MAC address prefixes) with short
vendor names, taken from the public MA-L listing of the IEEE Registration
Authority:

    https://standards-oui.ieee.org/oui/oui.txt
    https://regauth.standards.ieee.org/standards-ra-web/pub/view.html#registries

The listing is published by the IEEE Registration Authority so that anyone can
see which organisation an address block is assigned to. It carries no licence
of its own. The excerpt consists of factual assignments (prefix -> organisation)
only; the vendor names are shortened by us (for example "Apple" instead of the
registered legal name) and no addresses or other listing content are copied.
The same registry data is redistributed in full by many free-software
projects (for example Wireshark's manuf database, systemd's hwdb and the
Debian/Ubuntu ieee-data package). IEEE and the names of the listed
organisations are trademarks of their respective owners; their use here is
descriptive only and does not imply endorsement.

================================================================================
JA4 TLS CLIENT FINGERPRINT
================================================================================

crates/bitfrost-core/src/app/tls.rs computes the JA4 TLS client fingerprint,
implemented from the JA4 specification by FoxIO
(https://github.com/FoxIO-LLC/ja4). JA4 (TLS client fingerprinting only) is
licensed under the BSD 3-Clause licence below. Bitfrost implements none of the
other JA4+ methods (JA4S, JA4H, JA4X, JA4SSH, JA4T, ...), which are under the
FoxIO License 1.1.

Copyright (c) 2026 FoxIO
All rights reserved.
Software: JA4 (TLS client fingerprinting)

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

* Neither the name of FoxIO nor the names of its contributors may be used to
  endorse or promote products derived from this software without specific
  prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

================================================================================
IP TO ASN DATA (DB-IP LITE)
================================================================================

The binary embeds assets/asn/asn.bin, a compact conversion of the free
"IP to ASN Lite" database by DB-IP (https://db-ip.com). It maps IP address
ranges to autonomous system numbers and organisation names and is used only by
the topology map to group Internet hosts by provider.

    IP to ASN data: DB-IP.com, https://db-ip.com
    Source: https://db-ip.com/db/download/ip-to-asn-lite
    Licence: Creative Commons Attribution 4.0 International (CC BY 4.0),
             https://creativecommons.org/licenses/by/4.0/
    Snapshot: see `bitfrost diag` (asn snapshot) or assets/asn/README.md

Changes: rows without an AS (AS 0) are dropped, adjacent ranges of the same
AS are merged, and the table is re-encoded (tools/asn/build.py). The data is
provided by DB-IP "as is", without warranty. The FSF lists CC BY 4.0 as a
free licence compatible with the GNU GPL version 3.

The curated table of server-name suffixes and organisations
(crates/bitfrost-core/src/orgs.rs) is part of Bitfrost (GPL-3.0-only).

================================================================================
OTHER CONTENT
================================================================================

The shaders (assets/shaders), translations (assets/i18n), example
configuration, desktop file, icon and man page are part of Bitfrost and are
covered by LICENSE (GPL-3.0-only).
EOF
} > "$out"
rm -f "$out.tmp"
echo "wrote $out ($(wc -l < "$out") lines)"
