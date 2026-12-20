# Draft Updates: `ethene.wiki` Linux Installation Guide

> **Status:** Draft only — based on `[EXPERIMENTALLY VERIFIED]` Milestone 0a base-game testing (2026-12-19) and `[CONFIRMED FROM SOURCE]` audits. **Do not claim DQXClarity / live translation results here until `T-003` (Stages S5–S8) is executed.**

## Suggested Corrections / Clarifications

1. **Modern Proton 11 + `steamrt4` minimal setup (`[EXPERIMENTALLY VERIFIED]`):**
   - On `umu-run 1.4.3` + `steamrt4` + `cachyos-11.0-20261204-slr` (CachyOS `x86_64`, AMD RX 9070 XT), the base Free Trial (`8.1.347803.1 / 1.6.97629.0`) installed, patched (47 updates), played the opening cutscene with audio, and ran in a playable 3D zone (movement, camera, controller, chat, audio) using only:
     ```text
     PROTON_USE_WOW64=1
     GAMEID=umu-default
     PROTON_VERB=waitforexitandrun
     WINEPATH='C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game'
     ```
     *(Plus `DXVK_FILTER_DEVICE_NAME=9070` on dual-GPU hosts to avoid selecting the iGPU.)*
   - No `wmp11`, `jscript`/`vbscript` restores, `d3dx9_43`, `qasf`/`wmvdecod`/`wmadmod` overrides, `winetricks` fonts, or `PROTON_LOG=1` were required for crisp Japanese UI or opening cutscene playback on this runtime.
2. **Avoid unverified flags (`[CONFIRMED FROM SOURCE]`):**
   - Recommend dropping `WINE_DISABLE_FAST_ALLOC=1` unless a specific upstream Wine/Proton build documents it — no implementation was found in upstream Wine/Proton source during our audit.
3. **Avoid relying on `UMU_CONTAINER_NSENTER=1` (`[CONFIRMED FROM DOCS]`):**
   - Note open bug `umu-launcher #746` for container re-entry on newer GE-Proton builds with numeric `GAMEID`. Prefer launching `dqxclarity.exe` inside the primary game prefix/session using `SimultaneousLaunch` (once verified on Linux in our pending `T-003` test).
4. **Security & data-loss warnings (`[CONFIRMED FROM SOURCE]` / `[CONFIRMED FROM DOCS]`):**
   - Call out that `dqxclarity`'s `user_settings.ini` stores `DirectLogin` credentials and translation API keys in plaintext; prefer `SimultaneousLaunch` with the official launcher.
   - Call out that Easy Play (`かんたんプレイ`) characters are stored inside the prefix's `Documents/My Games/DRAGON QUEST X` folder and are permanently lost if the prefix is deleted before account registration.

## Still Pending Before Submitting

- [ ] Execute `T-003` (Stages S5–S8) for live DQXClarity `v6.9.0` + DragonHook + PacketWarden verification.
- [ ] Re-test cold relaunch (`S9`), clean second prefix (`S10`), and V5–V8 expansions if available.
