# Technical Feasibility Assessment — DQXPenguin

**Document status:** Planning baseline (research cutoff: December 19, 2026)  
**Target application:** Dragon Quest X Online (Windows Japanese client) + optional DQXClarity English translation layer on Linux and Steam Deck  
**Runtime execution status:** **0 runtime tests executed in this session.** All compatibility conclusions rest on source inspection, official documentation, static archive/binary analysis, and published community reports.

---

## Evidence Classification Legend

Every substantive claim in this repository's planning documents carries one of these tags:

| Tag | Meaning |
|---|---|
| `[CONFIRMED FROM SOURCE]` | Verified directly from upstream Git commits, source code, build workflows, Flatpak manifests, or static inspection of downloaded release archives/PE headers/ZIP directories. |
| `[CONFIRMED FROM DOCS]` | Verified from official vendor or upstream documentation (Square Enix, Microsoft, Valve, WineHQ, GitHub, Freedesktop, Ollama). |
| `[COMMUNITY-REPORTED]` | Published player report, wiki guide, Reddit/Hiroba post, or community helper trace (not yet reproduced by this project). |
| `[HYPOTHESIS]` | Engineering judgment, architectural recommendation, or causal inference requiring empirical validation. |
| `[UNTESTED]` | Behavior, version combination, or configuration that has not been independently verified yet. |
| `[EXPERIMENTALLY VERIFIED]` | Executed and reproduced by DQXPenguin on controlled hardware/prefixes. **Currently unused — zero tests executed during research/planning phase.** |

---

## Executive Verdict

**[HYPOTHESIS] Core feasibility: HIGH. Ongoing maintenance burden: MODERATE-TO-HIGH.**

Building a native Linux launcher that delivers an XIVLauncher-like experience for *Dragon Quest X Online* (DQX) in English is technically feasible without rewriting the game or reimplementing `dqxclarity`. As of December 2026:

- **[COMMUNITY-REPORTED]** The unmodified DQX Windows client (including Version 8.x updates released in 2026) reaches actual 3D gameplay **and** plays pre-rendered WMV3/WMAv2 movies on modern Linux under both **Wine 11.11 (new WoW64 + host GStreamer)** and **Proton-CachyOS `11.0-20260703-slr-x86_64`** / **`GE-Proton11-1`**.
- **[CONFIRMED FROM SOURCE]** `dqxclarity` `v6.9.0` (December 15, 2026) is no longer Python/PowerShell: it is a self-contained single-file `.NET 9.0` (`win-x64`) Avalonia `11.2.3` application that explicitly selects software Skia rendering for Wine/Proton compatibility and ships with its own runtime.
- **[HYPOTHESIS]** Keeping Windows `dqxclarity.exe` inside the **same Wine/Proton prefix and active container/wineserver session** as DQX—launched via `SimultaneousLaunch` (or `/r`) and supervised by an independent native Linux launcher—delivers both DragonHook static menu/story packs and PacketWarden live server-side translation while keeping maintenance manageable for a solo developer.

### Challenging Two Core Assumptions Early

1. **Runtime assumption (UMU + GE-Proton vs. plain Wine):**  
   The initial project brief naturally leaned toward `umu-launcher` + `GE-Proton`. However, **[COMMUNITY-REPORTED]** evidence as of December 2026 shows that **plain Wine 11.11 (new WoW64 + host GStreamer)** actually has the *strongest* end-to-end runtime trace (including in-game memory-projector FMVs without WMP11, DXVK, or Steam), whereas **GE-Proton 11** overhauled its media backend to `Quartz → Wine DMO → FFmpeg` (removing bundled GStreamer) and **Proton-CachyOS `11.0-20260703-slr`** retained both GStreamer and FFmpeg. Meanwhile, `umu-launcher` + pinned Proton provides vastly better cross-distro reproducibility and SteamOS readiness. **Decision:** Do not hardcode one runtime before Milestone 0. Benchmark both in M0 and keep a clean two-backend interface (`UmuProtonBackend` + `SystemWineBackend`).

2. **Native DQXClarity port / code-sharing assumption:**  
   Because `dqxclarity` migrated to C# and Avalonia, it is tempting to assume DQXPenguin should be written in C#/Avalonia to share code or run `dqxclarity` natively on Linux. Source inspection disproves this:
   - **[CONFIRMED FROM SOURCE]** `dqxclarity` uses Win32 named pipes with Windows SID ACLs (`\\.\pipe\dqxclarity`, `\\.\pipe\dqxclarity_web`), cross-bitness `x64 → x86` WOW64 `CreateRemoteThread` + `WriteProcessMemory` DLL injection (`PacketWarden.dll`, `LocaleHook.dll`), a closed-source prebuilt x86 `version.dll` proxy (DragonHook), registry checks, and Windows `HWND`/mutex calls.
   - **[CONFIRMED FROM DOCS]** Native Linux .NET `NamedPipeServerStream` uses Unix-domain sockets, so matching pipe names do **not** interoperate with Win32 pipes inside Wine/Proton.
   - **[CONFIRMED FROM SOURCE]** `dqxclarity` is licensed under the non-OSI **DON'T BE A DICK PUBLIC LICENSE v1.2** (explicitly forbidding redistribution intended to profit, including donations), and its 17 sibling repositories carry **no repository-wide license**. Code reuse is legally messy; invoking upstream releases externally is far cleaner.
   - **[HYPOTHESIS]** Furthermore, launching `dqxclarity.exe` in `SimultaneousLaunch` mode inside the same Proton container avoids UMU's unresolved `UMU_CONTAINER_NSENTER=1` multi-container re-entry bug ([umu-launcher #746](https://github.com/Open-Wine-Components/umu-launcher/issues/746)).

---

## Subsystem Feasibility Matrix

| Subsystem | Feasibility | Evidence Level | Key Finding / Constraint |
|---|---|---|---|
| **DQX Online Client & Patching** | **High** | `[CONFIRMED FROM SOURCE]` / `[COMMUNITY-REPORTED]` | All 6 bundled client binaries are 32-bit PE32 (`i386`). Runs cleanly in a 64-bit prefix with **new WoW64** (`PROTON_USE_WOW64=1` / `WINEARCH=wow64`). Official storage requirement is now **48 GB** (Version 8.0/8.1.2). |
| **Pre-rendered Cutscenes / Multimedia** | **Medium-High** | `[COMMUNITY-REPORTED]` / `[UNTESTED]` | Pipeline is WMV3 + WMAv2 inside ASF (`asfdemux`/`avdec_wmv3`/`avdec_wmav2` on Wine 11.11; `Wine DMO → FFmpeg` on GE-Proton 11; dual GStreamer+FFmpeg on Proton-CachyOS 11). Eliminates legacy `wmp11` hack on tested builds, **but** highly sensitive to runner regressions. |
| **Japanese Locale, Fonts & IME** | **High (display) / Medium (IME)** | `[CONFIRMED FROM DOCS]` / `[COMMUNITY-REPORTED]` | `ja_JP.UTF-8` locale + `fakejapanese_ipamona` (avoids `DQXConfig.exe` control overlap) + Wine-Gecko for launcher HTML panels. In-game IME works with TSF enabled (`TSFを有効にする`), but universal Fcitx5/IBus + Wayland/XWayland + Steam Deck OSK behavior is `[UNTESTED]`. |
| **DQXClarity v6.9.0 — Static Packs (DragonHook)** | **High** | `[CONFIRMED FROM SOURCE]` / `[COMMUNITY-REPORTED]` | `Game/version.dll` (prebuilt x86) loads loose files from `Game/mods` (including executable plugins `textfix.dll`, `textscroll.dll`). Requires `WINEDLLOVERRIDES="version=n,b"` on the game process. Reported working under Proton 10-34 ([dqxclarity #531](https://github.com/dqx-translation-project/dqxclarity/issues/531)); `v6.9.0` on Proton 11 / Wine 11.11 is `[UNTESTED]`. |
| **DQXClarity v6.9.0 — Live Translation (PacketWarden)** | **Medium-High** | `[CONFIRMED FROM SOURCE]` / `[COMMUNITY-REPORTED]` | Open-source x86 `PacketWarden.dll` communicates over `\\.\pipe\dqxclarity` and `\\.\pipe\dqxclarity_web`. Works when Clarity and `DQXGame.exe` share the exact same prefix and active wineserver/container. `v6.9.0` under December 2026 runtimes is `[UNTESTED]`. |
| **Local Ollama Integration** | **High** | `[CONFIRMED FROM SOURCE]` / `[HYPOTHESIS]` | `OllamaBackend` posts JSON to `http://localhost:11434/api/generate` (120 s timeout). Reachable from Wine/Proton sharing the host network namespace (prefer `127.0.0.1` over `localhost` if IPv6 resolution quirks occur). Latency vs. 6 s web-pipe timeout is `[UNTESTED]`. |
| **UMU Launcher 1.4.4 + Steam Runtime 4** | **High** | `[CONFIRMED FROM SOURCE]` | Both `GE-Proton11-19` and `Proton-CachyOS 11.0-20261204-slr` target **Steam Runtime 4 (`4183110` / `steamrt4`)**, not `sniper`. No DQX entry exists in `umu-database` or `umu-protonfixes`. Multi-process container re-entry (`UMU_CONTAINER_NSENTER=1`) has an open bug (`#746`). |
| **Flatpak Sandboxing & Steam Deck Gaming Mode** | **Medium** | `[CONFIRMED FROM SOURCE]` / `[COMMUNITY-REPORTED]` | Technically supported via `pressure-vessel`'s `wrap-flatpak.c` (`org.freedesktop.portal.Flatpak`), proven by Bottles bundling UMU `1.4.4` zipapp. Steam Deck Gaming Mode suffers from Gamescope multi-window focus friction ([gamescope #437](https://github.com/ValveSoftware/gamescope/issues/437)) and potential `xalia` startup conflict. Real-hardware Deck testing is `[UNTESTED]`. |
| **Legal, Licensing & ToS** | **Medium (manageable with boundaries)** | `[CONFIRMED FROM SOURCE]` / `[CONFIRMED FROM DOCS]` | Square Enix restricts modification, redistribution, and overseas use (Art. 2 & 5 Software License; Art. 8–9 User Agreement). DQXClarity uses DBAD v1.2; DragonHook has unknown author/license; `english.clpk` contains executable DLLs. Clean-room external manager with **zero redistribution** of proprietary/third-party binaries keeps risk contained. |

---

## Verification of Preliminary Findings (Project Brief vs. December 2026 Evidence)

| # | Preliminary Observation | December 2026 Verification | Evidence Tag |
|---|---|---|---|
| 1 | DQX Online has previously been playable through Wine and Proton. | **Confirmed & expanded.** Version 8.0/8.1.2 (2026) reportedly reaches gameplay + cutscenes on Wine 11.11, WineHQ Staging 11.11, Proton-CachyOS `11.0-20260703-slr`, and GE-Proton 11-1. | `[COMMUNITY-REPORTED]` |
| 2 | DQX Translation Project acknowledges Linux/Deck is possible but does not officially maintain Linux support. | **Confirmed.** [FAQ](https://dqx-translation-project.github.io/faq.html) explicitly states: *"no official support is provided. The developer has chosen not to chase the many WINE issues involved."* | `[CONFIRMED FROM DOCS]` |
| 3 | Older DQXClarity implementations used Python and PowerShell. | **Confirmed historical.** No Python, PowerShell, AutoHotkey, Frida, or `pymem` runtime remains in `v6.9.0`. Only legacy `app/updater.py` (5.x→6.x migration) and CI build `.ps1` scripts remain in the repo. | `[CONFIRMED FROM SOURCE]` |
| 4 | Recent versions migrated to C# and Avalonia. | **Confirmed.** `DqxClarity.csproj` targets `net9.0-windows`, embedded `.NET 9.0.23` runtime, Avalonia `11.2.3`, self-contained single-file `win-x64` (`dqxclarity.exe`, 112 MB uncompressed inside 48.12 MiB ZIP). No separate .NET install required in Wine. | `[CONFIRMED FROM SOURCE]` |
| 5 | Current translation ecosystem uses DragonHook, downloadable language packs, and runtime translation. | **Confirmed, with key nuance.** DragonHook (`version.dll`, prebuilt x86) **only** loads loose-file `.clpk` mods (`Game/mods`) and plugins (`textfix.dll`, `textscroll.dll`). **PacketWarden** (`PacketWarden.dll`, open-source x86) is a **separate** system handling live translation over Win32 named pipes. | `[CONFIRMED FROM SOURCE]` |
| 6 | Community Steam Deck script previously used `GE-Proton10-26` with `PROTON_USE_WOW64=1`. | **Confirmed & partially superseded.** The `@jmctune` gist (still pinned to `GE-Proton10-26` in script header, updated Oct 30, 2026) keeps `PROTON_USE_WOW64=1`. Ethene's Nov 26, 2026 wiki guide now recommends `proton-cachyos-11.0-20260703-slr-x86_64` (noting `GE-Proton11-1` works too) and `PROTON_USE_WOW64=1`. | `[CONFIRMED FROM SOURCE]` / `[COMMUNITY-REPORTED]` |
| 7 | Both game and translation tools may need to share the same Wine prefix. | **Confirmed & tightened.** Sharing the filesystem prefix alone is **insufficient**: live translation requires the same Wine prefix, user, compatible runtime binary, **and active wineserver/container session** for Win32 named pipes and cross-bitness process handles. | `[CONFIRMED FROM SOURCE]` / `[HYPOTHESIS]` |
| 8 | Game updates have historically introduced compatibility regressions. | **Confirmed.** Notable breaks: DQX 7.5/7.6 (Dec 2025 WoW64 crash at `012645AF` in `DQXTitle.exe`; `7.6.0b` launcher bug fixed in `7.6.0d`), Version 7 zone crashes, and Version 8.0 (June 25, 2026) raising disk requirements from 40 GB to 48 GB. | `[COMMUNITY-REPORTED]` / `[CONFIRMED FROM DOCS]` |

---

## Largest Technical & Non-Technical Obstacles (Ranked)

1. **Pre-rendered cutscene / WMV3 media pipeline fragility** — Different Wine and Proton branches ship incompatible media stacks (`winegstreamer` vs. `winedmo` + FFmpeg vs. legacy `wmp11`/`wsh57` DLL collisions). Even point releases drop patches (e.g., `GE-Proton11-18` accidentally omitted intended patches, requiring hotfix `11-19`).
2. **Unverified December 2026 runtime × DQXClarity `v6.9.0` matrix** — `v6.9.0` (Dec 15, 2026), `english.clpk` (Dec 19, 2026), `GE-Proton11-19` (Dec 14, 2026), and `Proton-CachyOS 11.0-20261204-slr` (Dec 16, 2026) have **not** been tested together yet. Community proof points lag behind by months (`5.25.0` on `GE-Proton10-34`, plain DQX on `Wine 11.11` / `Proton-CachyOS 20260703`).
3. **Square Enix game updates & DQXClarity weekly churn** — `dqxclarity` ships frequent releases (`v6.6.0`→`v6.9.0` in 16 days!) and `english.clpk` updates independently of git tags. Tightly coupling launcher internals to Clarity's UI, INI keys, or memory hooks would cause perpetual breakage.
4. **Multi-window Gamescope / Steam Deck Gaming Mode UX** — Running `DQXClarity` + `DQXBoot` + `DQXLauncher` + `DQXConfig` + `DQXTitle` + `DQXGame` inside Gamescope creates focus, OSK, and `xalia` conflict hazards.
5. **Licensing, ToS, and supply-chain integrity** — DBAD v1.2, 17 unlicensed sibling repos, closed-source `version.dll`, executable `.clpk` plugins (`textscroll.dll` imports Winsock!), unsigned upstream downloads, and Square Enix's Art. 2/5 restrictions mean DQXPenguin must stay strictly clean-room and non-redistributing.
6. **Plaintext credentials & destructive upstream updaters** — `dqxclarity`'s `user_settings.ini` stores Square Enix usernames, passwords, and API keys in plaintext; `UpdateService` deletes non-preserved files in its directory; `RebuildGameModsFromActive` wipes `Game/mods`.
7. **Easy Play permanent data-loss risk** — Unregistered Easy Play trial characters live inside the prefix's `Documents/My Games/DRAGON QUEST X` and are permanently lost if a prefix reset wipes them.

---

## Milestone 0 Go / No-Go Gates

Before writing **any** DQXPenguin GUI code, the CLI/script Proof of Concept (Milestone 0) must objectively verify:

- [ ] **Gate 1 (Base DQX):** From a clean isolated prefix, install `DQXInstaller_ft.zip`, complete `DQXBoot.exe` patching, pass login + opening movie with audio, enter a playable 3D zone, move the character, and play an in-game memory-projector movie (if accessible on trial) without crashing.
- [ ] **Gate 2 (DQXClarity static + live):** On the same prefix/session, launch latest `dqxclarity.exe` via `SimultaneousLaunch` with `WINEDLLOVERRIDES="version=n,b"`, confirm English menus (DragonHook), hand-translated story text, **and** live server-side NPC translation (PacketWarden) over both a free API and local Linux Ollama (`http://127.0.0.1:11434`).
- [ ] **Gate 3 (Reproducibility):** Cold relaunch after full exit/reboot **and** full clean-slate reproduction on a second fresh prefix succeed with documented exact runner versions, env vars, and step timings.
- [ ] **Gate 4 (Runtime choice):** Select primary consumer backend (`UmuProtonBackend` vs. `SystemWineBackend`) based on measured pass/fail results across Wine 11.11, `Proton-CachyOS 11.0-20260703-slr`, `Proton-CachyOS 11.0-20261204-slr`, `GE-Proton11-1`, and `GE-Proton11-19`.

**No-Go / Pivot triggers:**
- If `dqxclarity.exe` fails to render or inject `PacketWarden.dll` across *all* Wine 11 / Proton 11 builds tested, pause launcher GUI work and isolate the exact Wine/Proton regression first (consider pinning an older working runtime like `GE-Proton10-34` only after documenting trade-offs, or filing targeted upstream bug reports).
- If Square Enix introduces kernel anti-cheat or blocks Wine/Proton in a Version 8.x patch, stop and reassess project viability immediately.
