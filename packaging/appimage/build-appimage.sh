#!/usr/bin/env bash
# Builds Bitfrost-<version>-x86_64.AppImage from an already built binary.
#
#   packaging/appimage/build-appimage.sh <binary> <version> <output-dir>
#
# The AppImage contains only our binary, the desktop file and the icon. It
# links libasound.so.2 and glibc from the host and loads the GPU/window
# libraries (Vulkan/GL, X11/Wayland) at run time like the plain binary, so it
# runs on any desktop with ALSA and a glibc at least as new as the build host.
# An AppImage cannot carry file capabilities: demo and replay work, live
# capture needs the .deb/.rpm (or setcap on an extracted binary).
set -euo pipefail

bin="$1"
version="$2"
out="$(realpath "$3")"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
pkg="$here/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

appdir="$work/Bitfrost.AppDir"
install -Dm755 "$bin" "$appdir/usr/bin/bitfrost"
install -Dm755 "$here/AppRun" "$appdir/AppRun"
install -Dm644 "$pkg/bitfrost.desktop" "$appdir/bitfrost.desktop"
install -Dm644 "$pkg/bitfrost.desktop" "$appdir/usr/share/applications/bitfrost.desktop"
install -Dm644 "$pkg/bitfrost.png" "$appdir/bitfrost.png"
install -Dm644 "$pkg/bitfrost.png" "$appdir/usr/share/icons/hicolor/256x256/apps/bitfrost.png"
install -Dm644 "$pkg/bitfrost.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/bitfrost.svg"
ln -s bitfrost.png "$appdir/.DirIcon"
install -Dm644 "$pkg/../LICENSE" "$appdir/usr/share/doc/bitfrost/LICENSE"
install -Dm644 "$pkg/../THIRD_PARTY_LICENSES" "$appdir/usr/share/doc/bitfrost/THIRD_PARTY_LICENSES"

tool="${APPIMAGETOOL:-}"
if [ -z "$tool" ]; then
    tool="$work/appimagetool"
    curl -fsSL -o "$tool" \
        https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$tool"
fi

mkdir -p "$out"
# --appimage-extract-and-run: no FUSE needed (CI containers).
ARCH=x86_64 VERSION="$version" APPIMAGE_EXTRACT_AND_RUN=1 \
    "$tool" --no-appstream "$appdir" "$out/Bitfrost-$version-x86_64.AppImage"
echo "wrote $out/Bitfrost-$version-x86_64.AppImage"
