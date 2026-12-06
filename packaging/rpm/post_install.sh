# Bitfrost: give the binary the capabilities for live capture, so ordinary
# users can run `bitfrost run` / `bitfrost watch` without sudo.
BIN=/usr/bin/bitfrost
if command -v setcap >/dev/null 2>&1 \
    && setcap cap_net_raw,cap_net_admin+ep "$BIN" 2>/dev/null; then
    :
else
    echo "bitfrost: could not set the capture capabilities on $BIN." >&2
    echo "bitfrost: live capture (bitfrost run / watch) needs them; set them with" >&2
    echo "bitfrost:     sudo setcap cap_net_raw,cap_net_admin+ep $BIN" >&2
    echo "bitfrost: (needs setcap from libcap and a file system with extended" >&2
    echo "bitfrost: attributes). Bitfrost itself refuses to run as root." >&2
    echo "bitfrost: bitfrost demo and bitfrost replay work without them." >&2
fi
exit 0
