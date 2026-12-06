Bitfrost for Windows (x86_64)
=============================

Live matrix-style visualisation of network and disk traffic.
https://github.com/MrRolid/Bitfrost

This build contains the viewer with the synthetic demo and pcap/pcapng
replay. Live packet capture is Linux-only for now (a Windows capture backend
is planned).

Double-click bitfrost.exe to open the launcher menu (demo, pcap replay,
settings, devices, about).

This Windows build is provided as is: it is built and smoke-tested in CI
only and has not been tested by the author on real Windows hardware. Linux
is the primary platform. Feedback and bug reports via GitHub issues are
welcome.

From a terminal (cmd or PowerShell) in this folder use bitfrost-console.exe,
the same program as a console application, so the output shows up:

    bitfrost-console.exe diag                       check GPU, sound, built-in files
    bitfrost-console.exe demo                       synthetic traffic, all classes
    bitfrost-console.exe demo --profile office      the busy office machine
    bitfrost-console.exe replay capture.pcapng      replay a capture
    bitfrost-console.exe gen-pcap --out demo.pcap   write a synthetic capture
    bitfrost-console.exe --help                     all commands and options

In the window: ? or F1 shows the keys, L the legend, Esc or Q quits.

Graphics: Bitfrost tries Direct3D 12, then Vulkan, then OpenGL, and on a
machine without a usable GPU (a virtual machine without 3D acceleration, an
old laptop) the WARP software renderer of Windows. Software rendering is slow
but works; the HUD then says "reduced mode" (half resolution, no bloom, no
trails, fewer particles). `bitfrost-console.exe diag` lists every adapter and
why it was or was not chosen.

If something goes wrong, Bitfrost shows a message with the cause and what to
try, and always writes a log file:

    %LOCALAPPDATA%\Bitfrost\bitfrost.log

Requirements: Windows 10 or newer.

The example configuration is bitfrost.example.toml; copy it to
%APPDATA%\bitfrost\bitfrost.toml or to bitfrost.toml next to bitfrost.exe and
edit it, or pass a file with --config, e.g. bitfrost.exe demo --config my.toml

Licence: GPL-3.0-only (LICENSE). Third-party components and their licences:
THIRD_PARTY_LICENSES.
