# Packaging

Release assets are built by `.github/workflows/release.yml` when a tag `v*`
is pushed (or by running the workflow manually with an existing tag). They are
published as a GitHub pre-release named "Bitfrost <version>".

| Asset | Built from |
|---|---|
| `bitfrost-<version>-linux-x86_64` | `cargo build --release`, stripped |
| `bitfrost_<version>_amd64.deb` | `cargo deb` (`[package.metadata.deb]` in `crates/bitfrost/Cargo.toml`) |
| `bitfrost-<version>.x86_64.rpm` | `cargo generate-rpm` (`[package.metadata.generate-rpm]`) |
| `Bitfrost-<version>-x86_64.AppImage` | `appimage/build-appimage.sh` (appimagetool) |
| `bitfrost-<version>-windows-x86_64.zip` | `cargo build --release` on `windows-latest` (MSVC) |

The Linux build runs in an `ubuntu:20.04` container, so the binary needs
glibc 2.31 or newer; the workflow fails if a newer symbol version slips in.
At run time it needs `libasound.so.2` (ALSA) and loads the GPU and window
system libraries (Vulkan or OpenGL, X11 or Wayland) dynamically.

## Files

- `bitfrost.desktop` - desktop entry (plain `bitfrost`: the launcher menu; action "Live Capture").
- `bitfrost-kiosk.desktop` - autostart example for a lobby screen
  (`bitfrost --kiosk`; copy to `~/.config/autostart/`, see the README). Not
  installed by the packages.
- `bitfrost.svg`, `bitfrost.png` - application icon (original artwork, GPL).
  The PNG is rendered from the SVG with `render-icon.py` (ImageMagick 7).
- `bitfrost.1` - man page.
- `deb/postinst`, `rpm/post_install.sh` - run
  `setcap cap_net_raw,cap_net_admin+ep /usr/bin/bitfrost` after installation
  and explain what to do if it fails.
- `appimage/AppRun`, `appimage/build-appimage.sh` - AppImage (starts the demo
  when run without arguments).
- `windows/README.txt` - read-me shipped in the Windows zip.
- `third-party-licenses.sh` - regenerates `THIRD_PARTY_LICENSES` (cargo-about
  plus the bundled fonts and the OUI excerpt). Run it after dependency
  updates.

## Live capture and permissions

Bitfrost never runs as root. Live capture (`bitfrost run`, `bitfrost watch`)
needs `CAP_NET_RAW` (and `CAP_NET_ADMIN` for `--promisc`) as file
capabilities on the binary:

- `.deb` / `.rpm`: set by the post-install script. If it failed (no `setcap`,
  or a file system without extended attributes), run
  `sudo setcap cap_net_raw,cap_net_admin+ep /usr/bin/bitfrost`.
- bare binary: run the same `setcap` command on the file once, and again
  after every update (replacing the file drops the capabilities).
- AppImage: cannot carry file capabilities (the binary lives in a read-only
  image mounted at run time). Demo and pcap replay work directly; for live
  capture use the `.deb`/`.rpm`, or extract it (`--appimage-extract`) and run
  `setcap` on `squashfs-root/usr/bin/bitfrost`.
- Windows: demo and replay only; live capture is Linux-only for now.

## Local checks

    cargo deny check                     # licences, advisories, sources
    packaging/third-party-licenses.sh    # regenerate THIRD_PARTY_LICENSES
    cargo build --release -p bitfrost
    cargo deb -p bitfrost --no-build     # needs cargo-deb
    cargo generate-rpm -p crates/bitfrost   # needs cargo-generate-rpm
