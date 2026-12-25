<img src="assets/icon.svg" width="64" height="64" alt="Dewdrop icon">

# Dewdrop

*(Formerly DQXPenguin)* — Open-source native Linux compatibility launcher for *Dragon Quest X Online* (with optional `dqxclarity` English translation), built in Rust (`edition = "2024"`, `#![forbid(unsafe_code)]`, `iced 0.14`) under **GPL-3.0-or-later**.

## Status

- **M0a — Base DQX PoC (`[EXPERIMENTALLY VERIFIED]`):** Free Trial V1–V4.4 installed, patched (`8.1.347803.1 / 1.6.97629.0`), played opening cutscene with audio, and ran in a playable 3D zone on CachyOS `x86_64` + AMD RX 9070 XT (`umu-run 1.4.3` + `cachyos-11.0-20261204-slr`). See [M0a-base-dqx.md](docs/poc-results/M0a-base-dqx.md).
- **M1 — Headless Core & CLI (`[EXPERIMENTALLY VERIFIED]`):** Runtime catalog/installer with SHA-256/512 checks & rollback, UMU + System Wine backends, prefix deps/snapshots, official DQX detector & installer coordinator, isolated `ClarityManager` + read-only `.clpk` inspector, `GameSessionSupervisor`, and full CLI.
- **M2 — Native GUI & Packaging (`[EXPERIMENTALLY VERIFIED]` headless & packaging):** Privacy-safe allowlist diagnostics (`T-010`), `iced 0.14` shell/theme & 5-step First-Run Wizard with inline English "What to Click" guide (`T-011`), Home/Settings/Diagnostics/Uninstall views (`T-012`), and pinned tarball/AppImage release workflow (`T-013`). **117 passed, 0 failed, 1 ignored** across 5× stress runs (incl. 21/21 GUI & software-only `tiny-skia` tests), **9.4M** tarball & **9.6M** AppImage non-FUSE extract + leak-free `diagnostics preview` verified.
- **`[UNTESTED]`:** Live DQXClarity translation (`T-003`), interactive desktop GUI walkthrough, `<250 ms` startup timing, FUSE AppImage mount & GUI launch, Ubuntu/Fedora matrices, and real Steam Deck hardware.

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
cargo run -p dewdrop-cli -- check --prefix "$HOME/.local/share/dqxpenguin-poc/prefixes/umu-default"
cargo run -p dewdrop-cli -- diagnostics preview --prefix "$HOME/.local/share/dqxpenguin-poc/prefixes/umu-default"
```

## Safety & Clean-Room Rules

- **No proprietary bundling:** Dewdrop never bundles or mirrors Square Enix game files/installers, `dqxclarity` code/ZIPs, DragonHook `version.dll`, `.clpk` language packs, or Microsoft `wmp11` CABs.
- **Zero plaintext credential access:** Dewdrop never reads, writes, copies, displays, syncs, or exports `dqxclarity`'s `user_settings.ini` or `%APPDATA%/dqxclarity/cache/` cookies.
- **Isolated `dqxclarity` directory:** Kept inside `drive_c/dewdrop-tools/dqxclarity/` (with automatic symlink-safe fallback to legacy `drive_c/dqxpenguin-tools/dqxclarity/`) so its updater cannot wipe launcher or game files.
- **Easy Play data-loss guard:** Unregistered Easy Play (`かんたんプレイ`) characters live inside the prefix `Documents` folder and are permanently lost if deleted.

## Documentation

- [Packaging & Install Notes](packaging/README.md)
- [Architecture](docs/ARCHITECTURE.md) · [Compatibility](docs/COMPATIBILITY.md) · [Roadmap](docs/ROADMAP.md) · [Tasks](docs/TASKS.md) · [Risks](docs/RISKS.md) · [Upstream & Licensing](docs/UPSTREAM.md)

## License

`GPL-3.0-or-later` — see [LICENSE](LICENSE).
