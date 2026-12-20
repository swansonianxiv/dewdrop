# Draft Upstream PR: `Open-Wine-Components/umu-database`

> **Status:** Draft only — do not submit until checking `umu-database`'s current CSV/schema and `umu-protonfixes` entry conventions (and preferably after testing `S9`/`S10` and `GE-Proton11-19`).

## Proposed Game Entry

- **Title:** Dragon Quest X Online
- **Store / Region:** Square Enix standalone Windows installer (`JP`, `download.dqx.jp`)
- **Executable architecture:** `[EXPERIMENTALLY VERIFIED]` All 8 patched Version 8.1 executables (`Boot/DQXBoot.exe`, `Boot/DQXLauncher.exe`, `Boot/DQXTitle.exe`, `Boot/DQXUpdater.exe`, `Boot/DQXConfigMini.exe`, `Boot/DQXProfiler.exe`, `Game/DQXConfig.exe`, `Game/DQXGame.exe`) are **PE32 Intel i386 (32-bit GUI)**.
- **Working baseline (`[EXPERIMENTALLY VERIFIED]` 2026-12-19):**
  - `umu-run 1.4.3` + `steamrt4` + `cachyos-11.0-20261204-slr`
  - CachyOS `x86_64`, kernel `7.3.9-2-cachyos`, AMD Radeon RX 9070 XT (`DXVK_FILTER_DEVICE_NAME=9070`)
  - Minimal env:
    - `PROTON_USE_WOW64=1`
    - `GAMEID=umu-default`
    - `PROTON_VERB=waitforexitandrun`
    - `WINEPATH='C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game'`
  - Result: Free Trial V1–V4.4 install, launcher self-update to `8.1.347803.1 / 1.6.97629.0`, all 47 patches, opening cutscene + audio, login, playable 3D zone (movement, camera, controller, chat, audio).
- **Not required on Proton-CachyOS 11 / `steamrt4`:** `wmp11`, `jscript`/`vbscript` restores, `d3dx9_43`, `qasf`/`wmvdecod`/`wmadmod` overrides, `WINE_DISABLE_FAST_ALLOC=1`, `PROTON_LOG=1`, or `winetricks`.

## Pre-Submission Checklist

- [ ] Confirm exact `STORE`, `CODENAME`, and `UMU_ID` columns accepted by `umu-database` HEAD.
- [ ] Re-verify with `GE-Proton11-19` and `umu-run 1.4.4` (and note Steam Deck / Ubuntu results if available).
- [ ] Do not include any Square Enix binaries, URLs to paid installers, or `dqxclarity` links.
