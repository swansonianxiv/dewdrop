<img src="assets/icon.svg" width="64" height="64" alt="Dewdrop icon">

# Dewdrop

[![CI](https://github.com/swansonianxiv/dewdrop/actions/workflows/ci.yml/badge.svg)](https://github.com/swansonianxiv/dewdrop/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)

*(Formerly DQXPenguin)* — Open-source native Linux compatibility launcher for *Dragon Quest X Online* (with optional `dqxclarity` English translation), built in Rust (`edition = "2024"`, `#![forbid(unsafe_code)]`, `iced 0.14`) under **GPL-3.0-or-later**.

## Status

- **M0a — Base DQX PoC (`[EXPERIMENTALLY VERIFIED]`):** Free Trial V1–V4.4 installed, patched (`8.1.347803.1 / 1.6.97629.0`), played opening cutscene with audio, and ran in a playable 3D zone on CachyOS `x86_64` + AMD RX 9070 XT (`umu-run 1.4.3` + `cachyos-11.0-20261204-slr`). See [M0a-base-dqx.md](docs/poc-results/M0a-base-dqx.md).
- **M0b — Live DQXClarity Translation (`[EXPERIMENTALLY VERIFIED]`):** English menus, NPC nameplates, and live dialogue verified end-to-end on CachyOS `x86_64` + AMD RX 9070 XT (`T-003`).
- **M1 — Headless Core & CLI (`[EXPERIMENTALLY VERIFIED]`):** Runtime catalog/installer with SHA-256/512 checks & rollback, UMU + System Wine backends, prefix deps/snapshots, official DQX detector & installer coordinator, isolated `ClarityManager` + read-only `.clpk` inspector, `GameSessionSupervisor`, and full CLI.
- **M2 — Native GUI & Packaging (`[EXPERIMENTALLY VERIFIED]`):** Privacy-safe allowlist diagnostics (`T-010`), `iced 0.14` shell/themes/UI scaling & 5-step First-Run Wizard with inline English "What to Click" guide (`T-011`), Home/Settings/Diagnostics/Uninstall views (`T-012`), and pinned tarball/AppImage release workflow (`T-013`). Workspace suite currently passes **173 passed, 0 failed, 3 ignored**.
- **`[UNTESTED]`:** `<250 ms` startup timing, FUSE AppImage mount & GUI launch, Ubuntu/Fedora distro matrices, and real Steam Deck hardware.

## Quickstart

Launch the desktop app:

```sh
cargo run -p dewdrop-gui
```

Use software rendering if GPU rendering is unavailable:

```sh
ICED_BACKEND=tiny-skia cargo run -p dewdrop-gui
```

Read-only CLI checks (safe to run against an existing prefix):

```sh
cargo run -p dewdrop-cli -- check --prefix "/path/to/your/prefix"
cargo run -p dewdrop-cli -- diagnostics preview --prefix "/path/to/your/prefix"
```

Prebuilt Linux tarballs and AppImages are produced by the [Release workflow](.github/workflows/release.yml) when tagged releases are published under [GitHub Releases](https://github.com/swansonianxiv/dewdrop/releases).

## Safety & Clean-Room Rules

- **No proprietary bundling:** Dewdrop never bundles or mirrors Square Enix game files/installers, `dqxclarity` code/ZIPs, DragonHook `version.dll`, `.clpk` language packs, or Microsoft `wmp11` CABs.
- **Zero plaintext credential access:** Dewdrop never reads, modifies, copies, displays, syncs, or exports any existing `dqxclarity` `user_settings.ini` secrets or `%APPDATA%/dqxclarity/cache/` cookies. When `user_settings.ini` does not yet exist, Dewdrop may atomically create (`O_CREAT | O_EXCL | O_NOFOLLOW`, `0600`) non-secret defaults only.
- **Isolated `dqxclarity` directory:** Kept inside `drive_c/dewdrop-tools/dqxclarity/` (with automatic symlink-safe fallback to legacy `drive_c/dqxpenguin-tools/dqxclarity/`) so its updater cannot wipe launcher or game files.
- **Easy Play data-loss guard:** Unregistered Easy Play (`かんたんプレイ`) characters live inside the prefix `Documents` folder and are permanently lost if deleted.

## Documentation

- [Packaging & Install Notes](packaging/README.md)
- [Architecture](docs/ARCHITECTURE.md) · [Compatibility](docs/COMPATIBILITY.md) · [Roadmap](docs/ROADMAP.md) · [Tasks](docs/TASKS.md) · [Risks](docs/RISKS.md) · [Upstream & Licensing](docs/UPSTREAM.md)

## Reporting Issues

Please open an issue on [GitHub Issues](https://github.com/swansonianxiv/dewdrop/issues) and include the output of `dewdrop-cli diagnostics preview` (or the GUI Diagnostics view). Never attach `user_settings.ini`, API keys, passwords, or `%APPDATA%/dqxclarity/cache/` files.

## License

`GPL-3.0-or-later` — see [LICENSE](LICENSE). Bundled `DotGothic16` font is licensed under SIL OFL-1.1 — see [DotGothic16-OFL.txt](crates/dewdrop-gui/assets/fonts/DotGothic16-OFL.txt).
