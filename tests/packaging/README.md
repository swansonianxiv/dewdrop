# Release smoke tests

The Release workflow builds the Linux distribution artifacts once on Ubuntu 22.04,
then verifies the same artifacts inside Ubuntu 22.04, Ubuntu 24.04, Fedora
(current stable), and Arch Linux containers. It runs on pull requests, pushes to
main, tags, and manual runs. A tagged release remains a draft, and draft creation
waits for all four environments to pass.

Each environment verifies SHA-256 checksums, extracts both package types, checks
the CLI version, and launches both GUIs using an isolated first-run XDG profile,
an Xvfb display, and the tiny-skia software renderer. The AppImage test exercises
the actual no-FUSE extraction-and-run entry point. The window must become visible
and stay open briefly. The app runs without network access in CI; no game install,
account, or API key is required. Per-environment logs are available as workflow
artifacts.

For a local run, place both release downloads and SHA256SUMS.txt in a directory
and install Xvfb, xwininfo (usually x11-utils or xorg-xwininfo), D-Bus, basic X11
and font libraries, and the usual shell utilities. Then run:

```sh
bash tests/packaging/smoke-appimage.sh /path/to/release-files /tmp/dewdrop-smoke-logs
```

This is a packaging/startup test, not an end-to-end game test. It does not
validate FUSE mounting, actual AMD/NVIDIA/Intel graphics drivers, native Wayland,
Steam Deck Gamescope, Wine/Proton, installer interactions, game patching,
Square Enix authentication, or live English translation. Keep those in the
manual compatibility checklist until separately automated with suitable fixtures
and hardware.
