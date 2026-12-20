# Testing & Validation Strategy — DQXPenguin

**Document status:** Planning baseline (December 19, 2026)  
**Current test execution count:** **Host check (`T-001`) and base DQX Stages S1–S4 (`T-002`) `[EXPERIMENTALLY VERIFIED]` PASS on 2026-12-19** using `umu-run 1.4.3` + `cachyos-11.0-20261204-slr` (CachyOS `x86_64`, AMD RX 9070 XT dGPU, US trial account, no VPN — see [`docs/poc-results/M0a-base-dqx.md`](poc-results/M0a-base-dqx.md)). **M1 (`c8d725f`) and M2 (`T-010` `9a8dbbc`, `T-011` `d09fa93`, `T-012` `986b44c`, `T-013` `11b5a22`/`eb1f70e`/`aa551d4`, `PrefixLock` fix `73033de`) `[EXPERIMENTALLY VERIFIED]` headless & packaging** (`117 passed, 0 failed, 1 ignored` across 5× stress runs, 21/21 GUI & software-only `tiny-skia`, 9.4M tarball & 9.6M AppImage non-FUSE extract/CLI verified). Live GUI walkthrough, `<250 ms` startup timing, FUSE AppImage GUI exec, Ubuntu VM, real Steam Deck, Stages **S5–S8** (`T-003`), S9–S10, and alternate runtimes remain `[UNTESTED]`.

---

## 1. Guiding Rule

**Never treat opening `DQXLauncher.exe`, passing `DQXConfig.exe`, or reaching the title screen as proof of compatibility.** Every stage below is tested independently so failures pinpoint the exact subsystem (base game vs. Wine/Proton vs. media backend vs. DragonHook vs. PacketWarden vs. translation provider).

---

## 2. Milestone 0 — 10-Stage Independent PoC Verification Protocol

Execute each stage separately and record PASS / FAIL / BLOCKED + exact runtime version, env vars, logs (redacted), and screenshot/observation notes.

| Stage | Objective | Pass Criteria | Isolates Failure In |
|---|---|---|---|
| **S1** | Clean isolated environment | Fresh prefix created (new WoW64 verified); `ja_JP.UTF-8`, `fakejapanese_ipamona`, Gecko (for Wine), and disk headroom (≥60 GB) confirmed. | Host / runtime / prefix setup |
| **S2** | Official DQX installation | `DQXInstaller_ft.zip` downloaded from Square Enix, extracted cleanly, interactive installer completes (`Boot/DQXBoot.exe` & `Game/DQXGame.exe` present). Optional: user-owned expansion `Setup.exe` / individual `DQXVerNInstaller.exe` in **same** prefix. | Installer / InstallShield / WoW64 |
| **S3** | Official game patching | `DQXBoot.exe` runs from `Boot/` with `WINEPATH`; expected first self-update exit + relaunch handled; news HTML renders legibly; ~30 GB+ patch completes with zero errors. | `DQXBoot` / `DQXUpdater` / Gecko / TLS / network |
| **S4** | Login & actual gameplay | Account or Easy Play login succeeds; opening movie plays **with audio**; character enters a **playable 3D map**; movement, camera, menus, controller, and logout work; memory-projector FMV tested if accessible (and V7/V8 zone transition if expansion account). | Client runtime / WoW64 / D3D9 / WMV3 media / input |
| **S5** | Latest DQXClarity execution | Latest `dqxclarity.zip` (`v6.9.0+`) extracted to isolated prefix dir; launches cleanly (software Skia renders text/tabs, no crash/hang, `.net` extraction succeeds). | .NET 9 single-file / Avalonia SW Skia / Wine UAC |
| **S6** | Static English (DragonHook) | `Add DragonHook` places `Game/version.dll`; `WINEDLLOVERRIDES="version=n,b"` active on `DQXGame.exe`; `english.clpk` downloaded; **menus, items, spells, and monster names appear in English**. | `version.dll` override / DragonHook / `Game/mods` / plugins |
| **S7** | Hand-translated story | Trigger main story cutscene or dialog known to be hand-translated; confirm English rendering, wrapping, and no text truncation/crash. | `.clpk` ETP/RPS files / `textfix.dll` / `textscroll.dll` |
| **S8** | Live server-side translation | Speak to NPC with dynamic/server-side text; confirm `PacketWarden.dll` intercepts and translates via (a) a free API, (b) paid API if available, and (c) **local Linux Ollama (`http://127.0.0.1:11434`)**. Verify latency vs. 6 s web-pipe timeout separately. | `CreateRemoteThread` / Win32 named pipes / API / loopback |
| **S9** | Subsequent cold launches | Fully exit game + Clarity + wait for `wineserver` shutdown (and test once post-reboot); relaunch via `SimultaneousLaunch` (and test `/r`). Confirm no stale lock, duplicate process, or broken `.net`/DXVK cache. | Process lifecycle / cleanup / persistence |
| **S10** | Clean-slate reproduction | Repeat S1–S9 from a **brand-new empty prefix** using only the scripted procedure; record total wall-clock time and zero undocumented manual tweaks. | Reproducibility & hidden state |

---

## 3. Milestone 0 Runtime Benchmark Matrix

Benchmark these exact candidates across Stages S1–S10 (record WineD3D vs. DXVK and Steam Deck Gamescope separately):

| Candidate Runtime | Priority | Why Include | Status |
|---|---|---|---|
| **Plain Wine `11.11` (new WoW64 + host GStreamer)** | **Critical** | Strongest traced community evidence incl. FMVs without WMP11/DXVK | `[UNTESTED]` by us |
| **UMU `1.4.4` + `Proton-CachyOS 11.0-20260703-slr`** | **Critical** | Nov 2026 Ethene preferred Steam/cutscene build | `[UNTESTED]` by us |
| **UMU `1.4.3` + `Proton-CachyOS 11.0-20261204-slr`** | **Critical** | Latest Dec 2026 release (dual GStreamer + Wine DMO/FFmpeg) | **`[EXPERIMENTALLY VERIFIED]` PASS (S1–S4, 2026-12-19)**; S5–S10 pending |
| **UMU `1.4.4` + `GE-Proton11-1`** | High | Community-reported working on Wine DMO/FFmpeg backend | `[UNTESTED]` by us |
| **UMU `1.4.4` + `GE-Proton11-19`** | High | Latest Dec 2026 hotfix release (`Wine DMO → FFmpeg 62`) | `[UNTESTED]` by us |
| *Baseline negative check:* `PROTON_USE_WOW64=0` | Medium | Confirm failure mode & validate diagnostic message | `[UNTESTED]` by us |
| *Optional:* `PROTON_USE_XALIA=0` (Deck) | Medium (Deck) | Validate whether Xalia still conflicts with Clarity on Proton 11 | `[UNTESTED]` by us |

**Abbreviated check on env flags:** Test **minimal flags first**. Only add `d3dx9_43=n,b`, `qasf,wmvdecod,wmadmod=n,b`, `PROTON_LOG=1`, or `MESA_VK_WSI_PRESENT_MODE=mailbox` if a reproducible crash occurs — record *which* exact flag fixed it.

---

## 4. CI-Safe Automated Test Suite (M1+, Zero Proprietary Assets)

Runs in GitHub Actions without Square Enix files, DQXClarity binaries, or accounts:

1. **Unit tests (`dqxpenguin-core`):**
   - XDG path resolution & Windows↔Unix path mapping (including case-insensitive lookup & spaces in usernames).
   - Archive safety: reject zip-slip `../`, absolute paths, hard/symlink escapes, and oversized extraction bombs.
   - SHA-256 / SHA-512 verification against good, corrupted, and mismatched-size payloads.
   - Binary VDF (`shortcuts.vdf`) round-trip serialization preserving unknown keys and signed/unsigned AppID CRC32 math.
   - Locale (`ja_JP.utf8` / `ja_JP.UTF-8`) and `gst-inspect-1.0` output parsers.
   - `flock` exclusive locking & state-machine transition guards.
   - Diagnostic allowlist redactor fed synthetic secrets (usernames, home paths, Square Enix IDs, DeepL/OpenAI keys, `user_settings.ini`, IPs, VPN names, cookies).
2. **Benign concurrent-executable harness (Linux integration test):**
   - Two tiny harmless open-source Windows test binaries compiled or scripted solely for testing: Server creates a Win32 named pipe inside Wine/UMU and writes a registry key; Client connects to that pipe and verifies registry visibility.
   - Validates: same-prefix state sharing, concurrent execution, `waitforexitandrun` blocking vs. `run` vs. `runinprefix`, `UMU_CONTAINER_NSENTER=1` behavior (confirming `#746` with numeric vs. `umu-default` `GAMEID`), and Flatpak sandbox behavior — **with zero DQX involvement**.

---

## 5. Hardware & Distribution Test Matrix (M3–M4)

| Environment | Graphics / Compositor | Packaging Tested | Key Specific Checks |
|---|---|---|---|
| **CachyOS (x86_64) — *Primary Local Host*** | AMD RX 9070 XT (`Navi 48`, dGPU) + Radeon 610M (`Granite Ridge`, iGPU), Vulkan `1.4.370` | PoC scripts, Tarball, AppImage, Flatpak | `wine-11.23` pure new-WoW64, `umu-run 1.4.3` + `cachyos-11.0-20261204-slr` / `GE-Proton11-17`, multi-GPU `DXVK_FILTER_DEVICE_NAME`, nested `gamescope 3.17.1` (`1280×800`) |
| **Steam Deck (LCD/OLED) — *External / Community Beta*** | AMD RDNA2 / Gamescope + Plasma *(no local Deck available; AYN Thor is Android/ARM64)* | Flatpak + AppImage | Desktop setup → Gaming Mode handoff, OSK, controller nav, `xalia`, SD card install, 30/60 FPS & battery notes, persistence across SteamOS update |
| **Ubuntu LTS (24.04 / 26.04)** | NVIDIA + AMD (clean VM/host) | Tarball, AppImage, Flatpak | AppArmor nested `bwrap` policies, multilib `WINEARCH=wow64`, missing `ja_JP.UTF-8` locale warning |
| **Fedora / Bazzite** | Immutable / SELinux | Flatpak + AppImage | `whiptail`-free UX, SELinux labeling, external drives under `/run/media`, i386/GL32 extensions |

---

## 6. Security & Failure-Injection Tests (M1–M3)

- Corrupt runtime archive / wrong SHA-512 → rejects before extraction, leaves previous runtime intact.
- Unexpected archive root directory or symlink escaping target → aborts cleanly, deletes temp staging.
- Interrupted download (HTTP drop) → cleanly retries/resumes or discards partial temp file without corrupting active install.
- Missing or locked Freedesktop Secret Service keyring → degrades cleanly to session-only / `NONE` with clear UI message (never falls back silently to plaintext file!).
- Steam running during `shortcuts.vdf` write → refuses or prompts user to close Steam cleanly; creates `.bak` before atomic swap.
- Switching Proton version with stale `AppData/Local/Temp/.net` and `dxvk` caches → targeted repair recovers cleanly.
- Prefix uninstall when Easy Play local data detected → blocks behind explicit confirmation explaining permanent character loss.
- Missing i386/GL32 Flatpak extensions (`libdl.so.2` error simulation) → reports clear actionable message instead of silent crash.

---

## 7. M2 Morning Interactive Checklist (For Local Verification)

Run from repository root after **T-012** lands (test against a copy or read-only inspection first; never delete `$HOME/.local/share/dqxpenguin-poc/prefixes/umu-default` unless you intend to lose unregistered Easy Play saves):

1. **Launch GUI (GPU & software fallback):**
   - `cargo run -p dqxpenguin-gui` — confirm window opens smoothly at `1280×800`, resizes cleanly down to `960×640`, and crisp Astoltia Dusk styling renders.
   - `ICED_BACKEND=tiny-skia cargo run -p dqxpenguin-gui` — confirm software fallback renders cleanly.
2. **First-Run Wizard:** Step through **Game Folder → Game Edition → Optional English Translation → System Check → Install & Setup**. Point at the existing M0a prefix read-only first, verify free space + Easy Play warning badge + all 11 providers + 3-tab **"What to Click"** guide (red warning on `一括アンインストール`).
3. **Home View:** Confirm readiness badges, **Play in Japanese**, **Update Game** (relaunch banner), **Config Tool**, read-only **Inspect `.clpk` Pack…**, and collapsible **What to Click** guide.
4. **Settings & Advanced:** Toggle Gamescope / GPU filter (`9070`), expand Advanced drawer, confirm backend toggle, pinned runtime catalog, `PROTON_USE_XALIA=0`, `PROTON_LOG=1`, `PROTON_USE_WINED3D=1`, and prefix metadata snapshot creation (safe).
5. **Diagnostics:** Click **Generate / Refresh Preview**, check Text/JSON previews contain **zero** `$USER`, `$HOME`, or prefix paths, and test **Save Report…** to a temp path.
6. **Uninstall Guard:** Open **Uninstall** while pointing at the M0a prefix — confirm it refuses to delete an unmanaged external folder and clearly warns about Easy Play data loss.
7. **Optional deferred `T-003`:** Test DQXClarity install into `drive_c/dqxpenguin-tools/dqxclarity/` and **Play in English** (`SimultaneousLaunch`), verifying English menus + story + live NPC translation.
