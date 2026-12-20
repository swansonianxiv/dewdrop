# Agent-Ready Engineering Task Backlog — DQXPenguin

**Document status:** Planning baseline (December 19, 2026)  
**Delegation rule:** Use **Gemini Helium** / Orchestrator for research, audits, and M0 script prep. Once Rust coding starts in M1 (`T-004`+), assign complex source analysis, systems coding, compatibility debugging, and implementation tasks to **GPT-6.3 Astra** (`codex` / `gpt-6.3-astra`) when available (see [`AGENTS.md`](../AGENTS.md)). Never assign two parallel agents overlapping owned files.

> **Milestone 0a (`T-001`, `T-002`) approved by user on 2026-12-19.** Translation PoC (`T-003`) is deferred until M1 core code is underway. Do **not** scaffold Rust/GUI crates until M0a gameplay passes and user approves M1.

---

## Milestone 0 — Empirical Proof of Concept (`scripts/poc/` only; zero GUI code)

### T-001 — Host & Runtime Pre-Flight Diagnostic Script *(First Five — `[EXPERIMENTALLY VERIFIED]` 2026-12-19)*
- **Track:** Game & Runtime Compatibility
- **Recommended Owner:** Gemini Helium / Orchestrator (`implementation`)
- **Depends On:** User approval to enter M0 *(granted 2026-12-19)*
- **Owned Files:** `scripts/poc/check_env.sh`, `scripts/poc/lib_common.sh`, `scripts/poc/README.md`
- **Scope:** Read-only diagnostic script checking: OS/kernel/GPU driver (incl. multi-GPU dGPU+iGPU), Vulkan, `wine` version + pure new-WoW64 vs. multilib detection, `umu-run` version, Python 3.10+, `steamrt4` cache, `ja_JP.UTF-8` locale (`locale -a`), GStreamer elements (`asfdemux`, `avdec_wmv3`, `avdec_wmav2`, `videoconvert`, `audioconvert`, `audioresample`), `winetricks`, `gamescope`, free disk space (≥60 GB recommended), and local Ollama reachability (`http://127.0.0.1:11434/api/tags`). Zero system mutations.
- **Acceptance Criteria:** **PASS** — Executed `./scripts/poc/check_env.sh` (`10 PASS, 3 WARN, 0 FAIL`, exit `0`) and verified `./scripts/poc/check_env.sh --redacted` leaks zero `$HOME`/`$USER` strings. Warnings: dual GPUs (RX 9070 XT + Radeon 610M), missing `ja_JP.UTF-8` locale, missing `/usr/share/wine/gecko`.

### T-002 — Reproducible PoC Prefix, Install & Gameplay Scripts *(First Five — `[EXPERIMENTALLY VERIFIED]` PASS 2026-12-19)*
- **Track:** Game Compatibility
- **Recommended Owner:** Gemini Helium / Orchestrator (`implementation`) + User (interactive installer/login/gameplay on RX 9070 XT)
- **Depends On:** T-001
- **Owned Files:** `scripts/poc/install_dqx.sh`, `scripts/poc/run_dqx.sh`, `scripts/poc/lib_common.sh`, `docs/poc-results/M0a-base-dqx.md`
- **Scope:** Supports **two modes**: `--backend wine` (Wine 11.x new WoW64, `fakejapanese_ipamona`, Gecko check) and `--backend umu` (`umu-run` + pinned `PROTONPATH`, `PROTON_USE_WOW64=1`, `GAMEID=umu-default`), plus optional `--gamescope` (`1280×800`) and `--dxvk-device` for multi-GPU hosts. Downloads `DQXInstaller_ft.zip` directly from Square Enix with HTTP/size/ZIP check, runs interactive installer in isolated prefix, optionally runs user-supplied expansion `Setup.exe`/individual installers in **same** prefix, launches `Boot/DQXBoot.exe` with CWD `Boot/` and `WINEPATH`, handles expected first self-update exit + relaunch.
- **Acceptance Criteria:** **PASS (S1–S4)** on `umu-run 1.4.3` + `cachyos-11.0-20261204-slr` (RX 9070 XT, US trial account): crisp Japanese installer/launcher text, opening cutscene + audio, all 47 patches (`8.1.347803.1`), playable 3D zone with movement, camera, controller, keyboard chat, and audio. All 8 patched executables confirmed PE32 i386; footprint `32 GiB` game + `393 MiB` prefix. See [`docs/poc-results/M0a-base-dqx.md`](poc-results/M0a-base-dqx.md). *(S9 cold relaunch, S10 clean second prefix, `--gamescope`, `wine-11.23`, and `GE-Proton11-17` remain `[UNTESTED]`.)*

### T-003 — PoC DQXClarity Integration & Runtime Benchmark Report *(DEFERRED until M1 core scaffold)*
- **Track:** DQXClarity Compatibility
- **Recommended Owner:** GPT-6.3 Astra (`implementation` / `test`) + User (in-game visual verification)
- **Depends On:** T-002 + M1 core scaffold (`T-004`/`T-005`) per user preference
- **Owned Files:** `scripts/poc/run_clarity.sh`, `docs/poc-results/M0-benchmark.md`
- **Scope:** Downloads official `dqxclarity.zip` (`v6.9.0+`) into `drive_c/dqxpenguin-tools/dqxclarity/` (isolated!), records observed SHA-256, launches with `WINEDLLOVERRIDES="version=n,b"` and `SimultaneousLaunch` (optional `--autorun` testing `/r`). Tests Stages **S5–S10** across Wine 11.23, `Proton-CachyOS 11.0-20261204-slr` / `20260703-slr`, `GE-Proton11-17` / `11-19`, including free/paid APIs + local Ollama (`127.0.0.1:11434`), cold relaunch, and clean-slate reproduction.
- **Acceptance Criteria:** Complete `docs/poc-results/M0-benchmark.md` with PASS/FAIL/BLOCKED per runtime × stage, minimal proven env flags (debunking or confirming `PROTON_LOG=1`, `PROTON_USE_XALIA=0`, `d3dx9_43=n,b`), and clear recommendation of default consumer runtime.

---

## Milestone 1 — Headless Core Engine & CLI (Rust Workspace)

### T-004 — Rust Workspace Scaffold, XDG Layout, Locking & Safe Archives *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*
- **Track:** Core Architecture
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** M0a Go decision *(Rust + `iced` and `GPL-3.0-or-later` confirmed 2026-12-19)*
- **Owned Files:** `Cargo.toml`, `Cargo.lock`, `LICENSE`, `crates/dqxpenguin-core/src/{lib.rs,error.rs,paths.rs,host_env.rs,lock.rs,archive.rs,hash.rs,config.rs,logging.rs}`, `crates/dqxpenguin-cli/src/main.rs`, `.github/workflows/ci.yml`
- **Scope:** Clean-room GPL-3.0-or-later workspace (`edition = "2024"`, `#![forbid(unsafe_code)]`), XDG dirs, AppImage env scrubbing + Flatpak detection, `File::try_lock()` per-prefix lock, atomic config/state persistence with `sync_all()` + `.bak` recovery & secret-free errors, SHA-256/SHA-512 streaming verifier, hardened `RENAME_NOREPLACE` staging ZIP/TAR extractor (zip-slip/duplicate-header/symlink/TAR-metadata/zip-bomb defenses), `tracing` logs, CI (`ubuntu-22.04`).
- **Acceptance Criteria:** **PASS** — Byte-verified GNU GPLv3 `LICENSE`; 25 initial tests passing, 0 Clippy warnings, `cargo fmt --check` clean. *(GitHub-hosted CI & Rust 1.89 MSRV remain `[UNTESTED]`.)*

### T-005 — CompatibilityBackend Trait, Runtime Installer & Benign Pipe Harness *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*
- **Track:** Runtime Management
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-004
- **Owned Files:** `crates/dqxpenguin-core/src/runtime/{mod.rs,catalog.rs,installer.rs,umu.rs,wine.rs}`, `tests/fixtures/win_pipe_harness/`, `crates/dqxpenguin-core/tests/pipe_harness.rs`
- **Scope:** `CompatibilityBackend` + `SpawnSpec`/`ProcessRunner` DI trait (zero `sh -c`) + `UmuProtonBackend` + `SystemWineBackend`; Wine new-WoW64 vs. multilib detector; multi-GPU `DXVK_FILTER_DEVICE_NAME`/`DRI_PRIME`; pinned runtime catalog with HTTPS allowlist, SHA-256/SHA-512 verification, atomic publish & rollback; benign 2-process Win32 named-pipe test harness.
- **Acceptance Criteria:** **PASS** — 41 tests passing at completion + live upstream installs/rollback for all 3 catalog entries (`cachyos-11.0-20261204-slr`, `GE-Proton11-19`, `umu-launcher 1.4.4`); `live_pipe_and_registry` passed separately on Wine `11.23` and UMU `1.4.3`/`1.4.4` + Proton-CachyOS & GE-Proton `11-19`.

### T-006 — PrefixManager & Automated Dependencies (Locale, Fonts, Gecko) *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*
- **Track:** Runtime Management
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-005
- **Owned Files:** `crates/dqxpenguin-core/src/prefix/{mod.rs,deps.rs,snapshot.rs}`
- **Scope:** Isolated 64-bit WoW64 prefix init (`wineboot --init`), `ja_JP.UTF-8` check, `fakejapanese_ipamona` spec builder, Wine-Gecko & GStreamer element checks, `statvfs` disk-space guard, multi-GPU detection, SHA-256-verified metadata-only registry snapshots (excluding 32–48 GB game data), Easy Play deletion guard, targeted `.net`/`dxvk` cache cleanup.
- **Acceptance Criteria:** **PASS** — 54 tests passing at completion; live `prefix check` / `--json` verified on CachyOS (all 6 GStreamer elements + `ja_JP.utf8` + dual AMD GPUs detected).

### T-007 — Official DQX Installer & Expansion Coordinator *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*
- **Track:** Game Compatibility
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-006
- **Owned Files:** `crates/dqxpenguin-core/src/game/{mod.rs,detect.rs,installer.rs}`
- **Scope:** Trial download from `https://download.dqx.jp` (temp file, observed SHA-256 recorded, baseline size warning, 6 GiB cap, safe extract), existing installation detection (`Boot/DQXBoot.exe` + `Game/DQXGame.exe` + 4 optional exes), locked interactive trial & shared-prefix expansion installer specs, 48/60 GiB free-space pre-check.
- **Acceptance Criteria:** **PASS** — 65 tests passing at completion; live read-only `game detect` detected all 6 patched exes on the M0a prefix. *(Live interactive `game install` / `expand` via CLI remains `[UNTESTED]`.)*

### T-008 — DQXClarity Isolated Manager & Health Checker *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*
- **Track:** DQXClarity Compatibility
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-006
- **Owned Files:** `crates/dqxpenguin-core/src/clarity/{mod.rs,install.rs,clpk.rs}`
- **Scope:** Isolated `ClarityManager` (`drive_c/dqxpenguin-tools/dqxclarity/`) with strict release-layout validation & preservation of existing user data; read-only `CLPK` v1 header/payload inspector (executable plugin warnings, numeric/text `builtAt`); all-11 translation provider registry; `SimultaneousLaunch` (`version=n,b`, optional `/r`) spec builder. **Strictly zero access to `user_settings.ini` or cookies.**
- **Acceptance Criteria:** **PASS** — 75 tests passing at completion; Linux `inotify` tests verified zero access to synthetic `user_settings.ini`/cookies; read-only `clarity inspect-pack` verified real `english.clpk` (`1,164` entries, `textfix.dll` + `textscroll.dll`, matching payload SHA-256).

### T-009 — GameSessionSupervisor & CLI End-to-End Integration *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*
- **Track:** Core Architecture
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-007, T-008
- **Owned Files:** `crates/dqxpenguin-core/src/session/{mod.rs,state.rs}`, `crates/dqxpenguin-cli/src/{main.rs,commands.rs}`
- **Scope:** `SessionMachine` state machine (bounded 64-entry history), `/proc` prefix-scoped descendant tracking, exclusive locked `GameSessionSupervisor` with bounded self-update relaunches, read-only `check` preflight aggregator, and full CLI (`check`, `update`, `config-tool`, `play [--jp|--english]`, `uninstall --confirm-easy-play-loss`, plus all T-004–T-008 subcommands).
- **Acceptance Criteria:** **PASS** — **88 passed, 0 failed, 1 ignored** (`live_pipe_and_registry`, verified separately under Wine & UMU); read-only `check` / `--json` verified on real M0a prefix (`ready_for_japanese_play: true`, `ready_for_english_play: false`, Easy Play save warning active). *(Live CLI `play`/`update` & `T-003` Clarity run remain `[UNTESTED]`.)*

---

## Milestone 2 — MVP Native GUI (`dqxpenguin-gui`, `iced`) & Alpha Distribution

### T-010 — Privacy-Safe Diagnostics & Allowlist Exporter *(`[EXPERIMENTALLY VERIFIED]` COMPLETE `9a8dbbc`)*
- **Track:** Testing & Reliability
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-009
- **Owned Files:** `crates/dqxpenguin-core/src/diagnostics/{mod.rs,redact.rs}`, `crates/dqxpenguin-cli/src/{main.rs,commands.rs}`
- **Scope:** Allowlist-based report generator (version, runtime, OS/kernel/GPU, WoW64 mode, dep checks, error codes, disk category); preview model; automated synthetic-secret redaction test suite (zero paths, usernames, IDs, keys, IPs, `user_settings.ini`, cookies).
- **Acceptance Criteria:** **PASS** — 96 passed, 0 failed, 1 ignored (`live_pipe_and_registry`); synthetic-secret redaction, determinism, Linux `inotify`, and `0600` atomic export tests passed; read-only live M0a `diagnostics preview` (`--json` & text) verified zero sensitive leaks.

### T-011 — `dqxpenguin-gui` (`iced`) Shell, Theme & First-Run Wizard *(`[EXPERIMENTALLY VERIFIED]` headless `d09fa93`; live UI `[UNTESTED]`)*
- **Track:** Native Launcher UI
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-009
- **Owned Files:** `Cargo.toml`, `Cargo.lock`, `crates/dqxpenguin-gui/{Cargo.toml,src/{main.rs,app.rs,theme.rs,views/{mod.rs,wizard.rs}}}`
- **Scope:** MVU `iced 0.14` app (`wgpu` + `tiny-skia` software fallback), Astoltia Dusk theme, 1280×800 responsive layout (`960×640` min), 5-step first-run wizard including an **inline English "What to Click" guide** translating key Japanese installer, `DQXConfig`, and `DQXLauncher` buttons.
- **Acceptance Criteria:** **PASS (headless)** — 108 passed, 0 failed, 1 ignored (incl. 12 GUI & `iced_tiny_skia` 960×640/1280×800 layout tests), 0 Clippy warnings, software-only `tiny-skia` check passing, minimal 4-lib `ldd` linkage. *(`[UNTESTED]`: live desktop rendering, `<250 ms` startup timing, file dialogs, and interactive walkthrough.)*

### T-012 — Main Play / Update / Expansion / Clarity / Advanced / Uninstall Views *(`[EXPERIMENTALLY VERIFIED]` headless `986b44c`; live UI `[UNTESTED]`)*
- **Track:** Native Launcher UI
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-011, T-010
- **Owned Files:** `crates/dqxpenguin-gui/src/{main.rs,theme.rs,app.rs,views/{mod.rs,wizard.rs,errors.rs,home.rs,settings.rs,diagnostics.rs,uninstall.rs}}`
- **Scope:** One-click **Play** (English / Plain JP), **Update Game**, **Install Expansion**, Clarity install/update & read-only `.clpk` status (with ToS + plaintext `DirectLogin` warnings), plain-English error mapper, Advanced drawer (backend/runtime switch & rollback, `PROTON_USE_XALIA=0`, `PROTON_LOG=1`, `PROTON_USE_WINED3D=1`, snapshots, cache cleanup), diagnostics preview/save, safe uninstall dialog w/ Easy Play guard.
- **Acceptance Criteria:** **PASS (headless)** — **117 passed, 0 failed, 1 ignored** across 5× stress runs after `PrefixLock` fix `73033de` (incl. 21/21 GUI tests, software-only `tiny-skia`, and 5-screen `960×640`/`1280×800` layout checks), 0 Clippy warnings. *(`[UNTESTED]`: live interactive walkthrough, downloads/installs/gameplay, and live translation.)*

### T-013 — GitHub Releases Tarball & AppImage Packaging Pipeline *(`[EXPERIMENTALLY VERIFIED]` CachyOS non-FUSE `11b5a22`/`eb1f70e`/`aa551d4`; Ubuntu VM & GUI exec `[UNTESTED]`)*
- **Track:** Packaging & Distribution
- **Recommended Owner:** Orchestrator (`implementation`)
- **Depends On:** T-012
- **Owned Files:** `.github/workflows/release.yml`, `packaging/appimage/{AppRun,build_appimage.sh}`, `packaging/dqxpenguin.desktop`, `packaging/README.md`, `assets/icon.svg`
- **Scope:** Builds release tarball + AppImage (pinned `appimagetool 1.9.1` & `type2-runtime 20251108` SHA-256, `SHA256SUMS.txt`), desktop entry + Astoltia Dusk SVG icon, checks host Python 3.10+ for UMU zipapp fallback, runs workspace tests & `ldd` before packaging.
- **Acceptance Criteria:** **PASS (CachyOS release tarball + AppImage non-FUSE CLI)** — `cargo build --release --locked --workspace` (5.1M CLI, 16M GUI, 4-lib `ldd`), **9.4M** tarball & **9.6M** AppImage built cleanly; `--appimage-extract` CLI `--version` and leak-free read-only `diagnostics preview` verified. *(`[UNTESTED]`: GitHub-hosted CI run, FUSE AppImage GUI launch, and Ubuntu VM.)*

---

## Milestone 3 — Steam Deck, Flatpak, Repair & Translation Polish

### T-014 — SecretStore (`oo7` / Secret Service) & Ollama Host Monitor
- **Track:** Security & Translation UX
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-012
- **Owned Files:** `crates/dqxpenguin-core/src/secrets.rs`, `crates/dqxpenguin-core/src/clarity/ollama.rs`, `crates/dqxpenguin-gui/src/views/translation.rs`
- **Scope:** `oo7` Secret Service wrapper (`KEYRING → Session-Only → NONE` fallback, never silent plaintext); Ollama detector (`http://127.0.0.1:11434/api/tags`), pulled model selector, latency warning vs. 6 s web-pipe timeout; guided provider setup UI covering **all 10 `dqxclarity` backends** (DeepL, OpenAI/ChatGPT, OpenAI-compatible custom base URL, Google Cloud, Google Free, Google Translate PA, LibreTranslate, Yandex, Ollama, Echo/None) while noting Clarity's plaintext INI limitation.
- **Acceptance Criteria:** Degrades cleanly when keyring locked/absent; accurately detects local Ollama running vs. stopped.

### T-015 — Safe Binary `shortcuts.vdf` Steam Shortcut Manager
- **Track:** Packaging & Steam Deck
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-012
- **Owned Files:** `crates/dqxpenguin-core/src/steam/{mod.rs,vdf.rs,shortcuts.rs}`
- **Scope:** Native + Flatpak Steam discovery (symlink-deduped), binary KeyValues parser/serializer preserving unknown fields, CRC32 AppID math, Steam-running check, `.bak` backup + atomic replace, multi-account selector. Never forces Steam Windows compatibility on native launcher entry!
- **Acceptance Criteria:** Round-trip fuzz/unit tests preserve arbitrary existing Steam entries untouched; verified on Steam Desktop.

### T-016 — Flatpak Manifest (Bottles-Style Bundled UMU `1.4.4`)
- **Track:** Packaging & Distribution
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-013, T-005
- **Owned Files:** `packaging/flatpak/io.github.<org>.DQXPenguin.yml`, `packaging/flatpak/umu-launcher.yaml`
- **Scope:** Current Freedesktop runtime, bundled SHA-256-verified `umu-launcher 1.4.4` zipapp + GPLv3 license at `/app/bin/umu-run`, i386/GL32 extensions, minimal permissions (`--share=network/ipc`, `x11/wayland/pulseaudio`, `--device=dri`, `--allow=multiarch`, `--allow=per-app-dev-shm`, `--filesystem=xdg-data/umu:create`), NO `--talk-name=org.freedesktop.Flatpak`.
- **Acceptance Criteria:** Builds cleanly with `flatpak-builder`; benign 2-process pipe harness + real DQX install/play pass inside Flatpak sandbox on desktop + SteamOS.

### T-017 — Steam Deck Gaming Mode Controller UI & Repair/Rollback Flows
- **Track:** Native Launcher UI & Reliability
- **Recommended Owner:** GPT-6.3 Astra (`implementation`)
- **Depends On:** T-014, T-015, T-016
- **Owned Files:** `crates/dqxpenguin-gui/src/input/gamepad.rs`, `crates/dqxpenguin-gui/src/views/repair.rs`
- **Scope:** `gilrs` gamepad focus navigation (D-pad/A/B/Start), unmistakable focus rings at `1280×800`, OSK-friendly layout, `PROTON_USE_XALIA=0` toggle, targeted repair actions (clear Clarity `.net`/DXVK caches, reinstall deps/runtime without deleting 48 GB game), runtime rollback w/ prefix snapshot restore.
- **Acceptance Criteria:** Verified end-to-end on real Steam Deck hardware in Gaming Mode (Launch → Play → Exit → Return to Steam).

---

## Milestone 4 — Multi-Distro QA, Docs & Upstream Contributions

### T-018 — Multi-Distro Beta Test Pass & User Documentation
- **Track:** Testing & Reliability
- **Recommended Owner:** Orchestrator + User/Community testers
- **Depends On:** T-017
- **Owned Files:** `docs/USER_GUIDE.md`, `docs/TROUBLESHOOTING.md`, `docs/COMPATIBILITY.md` (updates)
- **Scope:** Run full matrix (CachyOS, SteamOS, Ubuntu LTS, Fedora/Bazzite); update compatibility matrix with `[EXPERIMENTALLY VERIFIED]` tags; write plain-English user/Deck guide.
- **Acceptance Criteria:** Zero P0/P1 blockers across matrix.

### T-019 — Upstream PRs (`umu-database`, `ethene.wiki`, opt-in `dqxclarity`)
- **Track:** Upstream Ecosystem
- **Recommended Owner:** GPT-6.3 Astra (`research`/`implementation`) + Orchestrator review
- **Depends On:** T-003 (can draft early), T-018
- **Owned Files:** External PR drafts only (`docs/upstream-prs/`)
- **Scope:** Draft minimal PRs for `umu-database` DQX entry, `ethene.wiki` Linux guide corrections, and optional `dqxclarity` diagnostic/hash-check PRs (respecting their non-Linux stance).
- **Acceptance Criteria:** Clean, reproducible, zero-noise submissions ready for maintainer review.

### T-020 — v1.0 Release Prep & Flathub Submission Readiness
- **Track:** Packaging & Distribution
- **Recommended Owner:** Orchestrator + GPT-6.3 Astra (`review`)
- **Depends On:** T-018
- **Owned Files:** `CHANGELOG.md`, `packaging/flatpak/metainfo.xml`, `README.md`
- **Scope:** Final security/license audit, AppStream metadata & screenshots, release notes, signed checksums, Flathub PR prep.
- **Acceptance Criteria:** All M0–M4 gates verified; clean-room audit passes (zero bundled proprietary/DBAD binaries).
