# Milestone 0a Verification Report — Base Dragon Quest X Online

**Date:** December 19, 2026  
**Verdict:** **PASS — Stages S1–S4 `[EXPERIMENTALLY VERIFIED]`**  
**Scope:** Base *Dragon Quest X Online* (V1–V4.4 Free Trial patched to `8.1.347803.1 / 1.6.97629.0`). Translation / DQXClarity (`T-003`, Stages S5–S8) intentionally deferred per user preference.

---

## 1. Test Environment

| Component | Verified Value |
|---|---|
| Host OS | CachyOS Linux (`x86_64`), kernel `7.3.9-2-cachyos` |
| GPU (pinned dGPU) | AMD Radeon RX 9070 XT (`Navi 48`, pinned via `DXVK_FILTER_DEVICE_NAME=9070`) |
| Secondary iGPU | AMD Radeon 610M (`Granite Ridge`), Vulkan `1.4.370` |
| Network / Account | US connection (no VPN), DQX Trial Account |
| Runtime | `umu-launcher 1.4.3` + `steamrt4` + `proton-cachyos-slr` (`cachyos-11.0-20261204-slr`) |
| Prefix Path | `$HOME/.local/share/dqxpenguin-poc/prefixes/umu-default` |

### Minimal Proven Environment Variables

```text
PROTON_USE_WOW64=1
GAMEID=umu-default
PROTON_VERB=waitforexitandrun
WINEPATH='C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game'
DXVK_FILTER_DEVICE_NAME=9070
```

### Workarounds Verified **NOT** Required on This Runtime

- No `wmp11` installation or `jscript.dll`/`vbscript.dll` restoration
- No `winetricks` packages (`fakejapanese_ipamona` not needed for crisp installer/launcher rendering)
- No `qasf`, `wmvdecod`, `wmadmod`, or `d3dx9_43` DLL overrides
- No `PROTON_LOG=1` stability hack
- No `WINE_DISABLE_FAST_ALLOC=1`
- No host `ja_JP.UTF-8` locale generation required
- No Steam client running

---

## 2. Stage-by-Stage Results (`[EXPERIMENTALLY VERIFIED]`)

| Stage | Status | Observed Evidence |
|---|---|---|
| **S1 — Clean isolated prefix** | **PASS** | Created isolated 64-bit WoW64 prefix at `$HOME/.local/share/dqxpenguin-poc/prefixes/umu-default`. |
| **S2 — Official trial install** | **PASS** | Downloaded `DQXInstaller_ft.zip` from Square Enix; `DQXInstaller_ft.exe` rendered crisp Japanese UI text (no `????` mojibake) and installed Versions 1–4 cleanly. |
| **S3 — Official patching** | **PASS** | `DQXBoot.exe` self-updated launcher to `8.1.347803.1 / 1.6.97629.0`; HTML banners, Japanese text, and launcher music all rendered cleanly; all 47 patch packages completed (~16 Mbps from Tokyo servers). |
| **S4 — Login, cutscene & 3D gameplay** | **PASS** | Opening pre-rendered cutscene rendered with audio/music; trial login succeeded; entered playable 3D zone; walking/movement, camera rotation, controller input, keyboard chat typing, and game audio all verified working. |

---

## 3. Patched Client Footprint & Executable Architecture (`[EXPERIMENTALLY VERIFIED]`)

- **Game directory size (`DRAGON QUEST X`):** `32 GiB` (fully patched V1–V4.4 trial; paid V5–V8 expansions add further content toward Square Enix's 48 GB official Windows requirement).
- **Wine prefix overhead (`umu-default`, excluding game dir):** `393 MiB`.
- **Total on-disk footprint:** `~32.4 GiB`.
- **PE architecture check (`file` on all 8 patched Version 8.1 executables):** Every binary remains **PE32 Intel i386 (32-bit GUI)**:

| Path | Size | PE Header |
|---|---:|---|
| `Boot/DQXBoot.exe` | `9.8M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 5 sections |
| `Boot/DQXConfigMini.exe` | `5.3M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 4 sections |
| `Boot/DQXLauncher.exe` | `7.8M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 4 sections |
| `Boot/DQXProfiler.exe` | `1.5M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 5 sections |
| `Boot/DQXTitle.exe` | `20M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 6 sections |
| `Boot/DQXUpdater.exe` | `3.2M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 5 sections |
| `Game/DQXConfig.exe` | `5.3M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 4 sections |
| `Game/DQXGame.exe` | `33M` | PE32 executable for MS Windows 6.00 (GUI), Intel i386, 6 sections |

---

## 4. Remaining Untested / Deferred Items

- **S5–S8 (`T-003`):** DQXClarity `v6.9.0`, DragonHook `version.dll` menus, hand-translated story, and PacketWarden multi-provider live translation — **deferred** until M1 core scaffold is underway per user preference.
- **S9:** Cold relaunch after full exit / post-reboot — `[UNTESTED]`.
- **S10:** Clean-slate second prefix reproduction — `[UNTESTED]`.
- **Alternate runtimes / compositors:** `--gamescope` (`1280×800`), `--backend wine` (`wine-11.23`), `GE-Proton11-17` / `11-19`, `Proton-CachyOS 11.0-20260703-slr` — `[UNTESTED]`.
- **Expansions & memory-projector FMVs:** V5–V8 expansion installation and Version 7/8 area transitions — `[UNTESTED]` (trial account only).

---

## 5. UX Discovery for Milestone 2 GUI

Even when installation and patching succeed cleanly without terminal friction, **Japanese-only buttons across InstallShield, `DQXConfig.exe`, and `DQXLauncher.exe` are opaque to English-speaking users.**

**Action for M2 (`T-011`):** Include an inline English **"What to Click"** step-by-step guide inside the First-Run Wizard translating key installer, updater, `DQXConfig`, and `DQXLauncher` controls (e.g., `一括インストール`, `終了する`, `バージョンアップ進行状況`, `コンフィグ`, `プレイ`, `スクウェア・エニックス アカウントでプレイ`, `かんたんプレイ`).
