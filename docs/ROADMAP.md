# Feature Tiering & Phased Roadmap — DQXPenguin

**Document status:** Planning baseline (December 19, 2026)  
**Effort basis:** Realistic **solo developer assisted by coding agents** (part-time/focused cadence). Local testing runs on **CachyOS + AMD Radeon RX 9070 XT** (US trial account, no VPN required) with nested `gamescope` (`1280×800`) for handheld layout checks; **real Steam Deck hardware validation** relies on external/community beta testers (user's handheld is an AYN Thor, Android 13 / ARM64, out of scope).

---

## 1. Proposed Features — MVP vs. Post-MVP vs. Long-Term

Every feature from the project brief is placed explicitly below.

| Feature | Tier | Rationale |
|---|---|---|
| Automatic game installation (trial download + interactive wrapper) | **MVP** | Downloads `DQXInstaller_ft.zip` directly from Square Enix; runs official interactive installer in managed prefix. |
| Existing installation detection | **MVP** | Detects valid `Boot/DQXBoot.exe` + `Game/DQXGame.exe` paths (including user-selected existing prefixes). |
| Free trial support | **MVP** | Primary entry path for new players; zero purchase required to test gameplay. |
| Expansion installation support | **MVP** | Runs user-supplied `Setup.exe` / individual `DQXVerNInstaller.exe` inside the **same** prefix (preserving trial upgrade flow). |
| Managed Wine prefixes | **MVP** | Isolated, single-purpose 64-bit WoW64 prefix with exclusive `flock` locking. |
| Automatic compatibility runtime downloads | **MVP** | Fetches pinned, SHA-512-verified Proton release (and UMU `steamrt4` when using UMU backend). |
| Automatic dependency configuration | **MVP** | Applies WoW64, `ja_JP.UTF-8` detection/warning, `fakejapanese_ipamona`, and Wine-Gecko checks automatically. |
| Game update management | **MVP** | Launches `Boot/DQXBoot.exe` with `WINEPATH`, handles expected first self-update exit + relaunch guidance. |
| DQXClarity installation & updates | **MVP** | Downloads official `dqxclarity.zip` into isolated directory, configures `WINEDLLOVERRIDES="version=n,b"`, respects Clarity's update boundary. |
| Japanese font & locale configuration | **MVP** | Prevents `????` mojibake and `DQXConfig.exe` control overlap. |
| One-click launching | **MVP** | Single **Play** button supporting both English (`SimultaneousLaunch` + `/r`) and Plain Japanese mode. |
| Installation verification | **MVP** | Pre-flight check covering disk space (48 GB req / 60 GB warn), prefix health, locale, fonts, media elements, runtime integrity. |
| Diagnostic logging | **MVP** | Rotated local session logs (`~/.local/state/dqxpenguin/logs/`) with basic secret stripping. |
| Clean uninstallation | **MVP** | Removes managed prefix/runtime safely with **mandatory Easy Play permanent data-loss warning**. |
| English translation pack management | **Post-MVP** | Native status inspection of `english.clpk`, built-at date, plugin presence warning, optional update trigger (non-destructive). |
| Translation provider configuration | **Post-MVP** | Guided setup UI (DeepL/OpenAI/Google/free/Ollama) with clear warning about Clarity's plaintext `user_settings.ini`. |
| Optional local Ollama integration | **Post-MVP** | Detects host Ollama (`127.0.0.1:11434`), checks pulled models, suggests low-latency models, shows health status. |
| Controller configuration | **Post-MVP** | Launches `Game/DQXConfig.exe` cleanly + ships documented Steam Input template guide (XInput + trackpad mouse). |
| Steam shortcut generation | **Post-MVP** | Safe atomic binary `shortcuts.vdf` editor (native + Flatpak Steam discovery, Steam-running guard, backup). |
| Steam Deck Gaming Mode support | **Post-MVP** | 1280×800 gamepad-navigable `iced` UI, `PROTON_USE_XALIA=0` toggle, Desktop→Gaming Mode handoff UX. |
| Repair functionality | **Post-MVP** | Targeted repair (clear Clarity `.net`/DXVK caches, verify/repair prefix deps, reinstall runtime) **without** deleting 48+ GB game files. |
| Compatibility runtime rollback | **Post-MVP** | Switch back to previous pinned runtime **with prefix metadata/registry snapshot restore**. |
| Exportable, privacy-safe troubleshooting reports | **Post-MVP** | Allowlist-generated structured bundle with preview before save (zero usernames, paths, IDs, keys, IPs, `user_settings.ini`). |
| Multiple installation profiles | **Long-Term** | Separate trial/paid/experimental-runtime prefixes side-by-side. |

**MVP summary:** A user on desktop Linux can install DQXPenguin (tarball/AppImage), pick a directory, install the free trial (or point to an existing install / add user-owned expansions), automatically configure WoW64 + Japanese fonts + pinned runtime, install DQXClarity into an isolated directory, click **Play** to launch in English (or Japanese), update cleanly, diagnose failures via logs, and uninstall safely.

---

## 2. Phased Milestones & Estimates

| Milestone | Scope | Depends On | Key Deliverables | Objective Exit / Acceptance Criteria | Effort |
|---|---|---|---|---|---|
| **M0a — Base DQX PoC *(`[EXPERIMENTALLY VERIFIED]` PASS 2026-12-19)*** | `scripts/poc/` only (`T-001`, `T-002`). Zero Rust/GUI code. | User approval *(granted 2026-12-19)* | `check_env.sh`, `install_dqx.sh`, `run_dqx.sh`, `README.md`, [`M0a-base-dqx.md`](poc-results/M0a-base-dqx.md) | **PASS** — Stages S1–S4 verified end-to-end (trial install, 47-patch update, opening cutscene + audio, 3D zone movement/camera/controller/chat/audio) on CachyOS RX 9070 XT (`umu-run 1.4.3` + `cachyos-11.0-20261204-slr`). | **Done (~1 day)** |
| **M0b — Translation PoC *(DEFERRED)*** | `T-003` (`run_clarity.sh` + multi-provider matrix). Deferred until M1 core scaffold is underway per user preference. | M1 core scaffold (`T-004`/`T-005`) | `run_clarity.sh`, `docs/poc-results/M0-benchmark.md` | Stages S5–S10 pass across DragonHook + PacketWarden + selected providers (model all 10 Clarity backends + Ollama). | **~1 week** |
| **M1 — Headless Core & CLI *(`[EXPERIMENTALLY VERIFIED]` COMPLETE 2026-12-19)*** | Rust workspace (`dqxpenguin-core`, `dqxpenguin-cli`, `GPL-3.0-or-later`). | M0a Go decision | `T-004`–`T-009`: XDG layout, `flock`, `RuntimeCatalog` + SHA-256/512 `RuntimeInstaller`, safe extractor, `UmuProtonBackend` + `SystemWineBackend`, `PrefixManager`, `InstallCoordinator`, isolated `ClarityManager` + CLPK inspector, `GameSessionSupervisor`, benign 2-process pipe harness, full CLI | **COMPLETE** — 88 passed, 0 failed, 1 ignored (`live_pipe_and_registry` passed separately under Wine 11.23 & UMU 1.4.3/1.4.4); live upstream runtime installs/rollback & read-only M0a `check`/`game detect`/`clarity inspect-pack` verified *(live CLI `play`/`update` & `T-003` Clarity run pending)*. | **Done** |
| **M2 — MVP Native GUI (Alpha) *(`[EXPERIMENTALLY VERIFIED]` headless & packaging 2026-12-20)*** | `dqxpenguin-gui` (`iced 0.14`) + tarball & AppImage. | M1 | `T-010` (`9a8dbbc`), `T-011` (`d09fa93`), `T-012` (`986b44c`), `T-013` (`11b5a22`/`eb1f70e`/`aa551d4`), `PrefixLock` fix (`73033de`) | **117 passed, 0 failed, 1 ignored** (5× stress runs, 21/21 GUI & software-only `tiny-skia`), 9.4M tarball & 9.6M AppImage non-FUSE extract/CLI verified. *(`[UNTESTED]`: live GUI walkthrough, `<250 ms` startup, FUSE GUI exec, Ubuntu VM, Steam Deck, & `T-003`.)* | **Done (headless)** |
| **M3 — Steam Deck, Flatpak & Polish** | Consumer hardening & Deck UX. | M2 | Flatpak manifest (Bottles-style bundled UMU `1.4.4`), Steam `shortcuts.vdf` generator, 1280×800 controller UI, Ollama monitor, targeted repair + rollback w/ prefix snapshot, allowlist diagnostic exporter | Installs cleanly via Flatpak on desktop Linux & SteamOS; launches from Gaming Mode with controller; diagnostic export passes synthetic-secret redaction tests. | **3–4 weeks** |
| **M4 — Beta, Multi-Distro QA & v1.0** | Validation, docs, upstream PRs. | M3 | Test matrix pass (CachyOS, SteamOS, Ubuntu LTS, Fedora/Bazzite), Flathub submission prep, `umu-database`/`umu-protonfixes` PR, `ethene.wiki` doc updates, user guide, v1.0 release | Zero P0/P1 blockers across test matrix; rollback & Easy Play warnings verified; reproducible clean-slate install documented. | **2–3 weeks** |
| **M5 — Long-Term Maintenance** | Ongoing compatibility & power features. | M4 | Multiple profiles, signed remote runtime catalog, game patch regression response, optional `dqxclarity` opt-in PRs, AUR/`.deb`/`.rpm` | Active tracking of DQX 8.x+ patches, GE-Proton/Proton-CachyOS updates, and Clarity releases. | **Ongoing** |

### Cumulative Effort Summary
- **M0 (PoC validation):** ~1–2 weeks
- **MVP Alpha (M0–M2):** **~7–10 weeks**
- **Polished v1.0 incl. Flatpak & Steam Deck (M0–M4):** **~12–17 weeks**

```mermaid
flowchart LR
  M0["M0: PoC Scripts (1-2w)"] --> M1["M1: Core + CLI (3-4w)"]
  M1 --> M2["M2: MVP iced GUI (3-4w)"]
  M2 --> M3["M3: Flatpak + Deck + Polish (3-4w)"]
  M3 --> M4["M4: Multi-Distro Beta + v1.0 (2-3w)"]
  M4 --> M5["M5: Ongoing + Profiles"]
```

> **Scope guard:** M0 is a strict gate. If M0 uncovers a blocker in Wine/Proton or DQXClarity `v6.9.0`, pause M1–M2 and solve or re-scope that blocker first.
