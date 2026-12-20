# Compatibility Matrix & Runtime Specification — DQXPenguin

**Research cutoff:** December 19, 2026  
**Experimental status:** **Base DQX Stages S1–S4 `[EXPERIMENTALLY VERIFIED]` PASS on 2026-12-19** using `umu-run 1.4.3` + `steamrt4` + `cachyos-11.0-20261204-slr` on CachyOS RX 9070 XT (minimal flags only — no `wmp11`, no `winetricks`, no media overrides, no host `ja_JP.UTF-8`; all 8 patched Version 8.1 executables confirmed PE32 `i386`; see [`docs/poc-results/M0a-base-dqx.md`](poc-results/M0a-base-dqx.md)). Translation/DQXClarity (S5–S8) and alternate runtimes remain `[UNTESTED]`.

---

## 1. Compatibility Runtime Comparison Matrix

Evaluates all candidate compatibility runtimes across the 10 required engineering dimensions. Ratings reflect architectural suitability for DQXPenguin (`[HYPOTHESIS]` grounded in `[CONFIRMED FROM SOURCE]` and `[COMMUNITY-REPORTED]` evidence).

| Runtime | Reliability (DQX) | Compatibility Evidence | Distro / System Requirements | Dependency Management | Version Pinning | Reproducibility | Maintainability (Solo) | Steam Deck Suitability | Steam Independence | Long-Term Support |
|---|---|---|---|---|---|---|---|---|---|---|
| **System Wine** (e.g. `11.11`) | High (if configured) | **Strongest traced** (`[COMMUNITY-REPORTED]`: CachyOS 11.11 gameplay + FMV) | Host Wine, 32/64 libs, host GStreamer, Gecko, fonts | Weak (distro packages vary) | Weak (rolling distros advance) | Low–Medium | Low | Poor–Medium (SteamOS rootfs read-only) | **Yes** | High (upstream Wine) |
| **Wine-Staging** (e.g. `11.11`) | Medium–High | Positive Ubuntu 24.04 report (`[COMMUNITY-REPORTED]`) | Same as Wine + staging patches | Weak | Weak | Low–Medium | Low–Medium | Poor–Medium | **Yes** | Medium (experimental patches) |
| **Valve Proton** (`11.0-3`) | Medium | Inconsistent/incomplete current DQX reports (`[UNTESTED]`) | Requires Steam client | Managed by Steam | Medium | Medium (Steam-controlled) | Low | **Excellent** (native Steam) | **No** | High (Valve) |
| **GE-Proton** (via Steam) | Medium–High | `10-26`/`10-34`/`11-1` reports; `11-19` `[UNTESTED]` | Steam + manual compat tool install | Self-contained tarball | Good | Good | Low | **Excellent** | **No** (via Steam) | High (GE + UMU official support) |
| **Proton-CachyOS SLR** (via Steam) | High (reported) | `11.0-20260703-slr` recommended on Ethene (`[COMMUNITY-REPORTED]`) | Steam + manual compat tool install | Self-contained SLR tarball | Good | Good | Medium (many variants) | Good | **No** (via Steam) | Medium–High |
| **UMU 1.4.4 + GE-Proton** | High (projected) | `GE-Proton11-1` reported working via UMU (`[COMMUNITY-REPORTED]`) | `umu-run` + Python 3.10+ + `steamrt4` | **Excellent** (auto-fetches `steamrt4`) | **Excellent** (explicit `PROTONPATH`) | **Excellent** | Medium | **Very Good** | **Yes** (downloads from Valve repo) | High |
| **UMU 1.4.3/1.4.4 + Proton-CachyOS SLR** | **High (verified base)** | **`[EXPERIMENTALLY VERIFIED]` PASS S1–S4 on `20261204-slr`** (2026-12-19); `20260703-slr` `[UNTESTED]` | `umu-run` + Python 3.10+ + `steamrt4` | **Excellent** | **Excellent** | **Excellent** | Medium | **Very Good** | **Yes** | Medium–High |
| **Lutris Integration** | Medium–High | Oct 2026 JP Ubuntu Studio V8 report (`[COMMUNITY-REPORTED]`) | Requires Lutris installed | Managed by Lutris | Medium | Medium | Low code, **high external coupling** | Good | **Yes** | High |
| **Launcher-Managed Custom Wine** | Unproven | Requires building/maintaining own Wine fork | Launcher ships Wine + libs + codecs | Launcher owns everything | Excellent | Excellent | **Very High (avoid!)** | Good | **Yes** | **Poor for solo dev** |
| **Launcher-Managed UMU + Pinned Proton** | **Highest target** | Pending M0 benchmark | Launcher selects/verifies; UMU runs `steamrt4` | **Excellent** (isolated & verified) | **Excellent** (manifest + SHA-512) | **Excellent** | **Medium** (sweet spot) | **Very Good** | **Yes** | **High** |

### Runtime Strategy Decision

**[HYPOTHESIS]** Build a two-backend `CompatibilityBackend` abstraction (no custom Wine fork, no hard Lutris dependency):
1. **`UmuProtonBackend` (primary consumer / Steam Deck target):** Uses `umu-launcher 1.4.4` + pinned, checksum-verified `GE-Proton` or `Proton-CachyOS SLR` with Steam Runtime 4 (`4183110`).
2. **`SystemWineBackend` (PoC reference + desktop power-user option):** Uses host Wine 11.x (new WoW64) + host GStreamer + Wine-Gecko when users prefer minimal downloads or when a Proton media regression strikes.

Final default promotion (Wine 11.11 vs. `Proton-CachyOS 11.0-20260703-slr` vs. `Proton-CachyOS 11.0-20261204-slr` vs. `GE-Proton11-19`) is **strictly gated on Milestone 0 empirical results**.

---

## 2. Executable, Prefix & Patching Requirements

- **32-bit client inside 64-bit new-WoW64 prefix:** All 6 core binaries inspected from the trial cabinet (`DQXBoot.exe`, `DQXLauncher.exe`, `DQXConfig.exe`, `DQXGame.exe`, `DQXTitle.exe`, `DQXUpdater.exe`) are PE32 `i386` `[CONFIRMED FROM SOURCE]`.
  - Under **Proton 10/11**: `PROTON_USE_WOW64=1` selects `bin-wow64` (Proton 10) or `WINEARCH=wow64` (Proton 11) `[CONFIRMED FROM SOURCE]`. Without it, `DQXTitle.exe` crashes with an access violation at `012645AF` before media/D3D9 load `[COMMUNITY-REPORTED]`.
  - Under **multilib WineHQ 11.x**: explicitly set `WINEARCH=wow64` `[COMMUNITY-REPORTED]`.
  - Under **pure new-WoW64 Wine builds** (e.g., CachyOS system Wine): standard `WINEARCH=win64` already uses new WoW64 `[COMMUNITY-REPORTED]`.
  - Legacy `WINEARCH=win32` is **not** equivalent to new WoW64.
- **Single persistent prefix per installation:** Trial (`DQXInstaller_ft.exe`), expansion installers (`Setup.exe` / `DQXVerNInstaller.exe`), `DQXBoot.exe`, and `DQXClarity.exe` **must** share the same prefix (`WINEPREFIX` / `STEAM_COMPAT_DATA_PATH`). Expansion installers check existing registry/install state.
- **Working directory & `WINEPATH`:** Launch `DQXBoot.exe` with CWD set to `.../DRAGON QUEST X/Boot` and `WINEPATH='C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game'` (prevents `ErrorCode = 2` when the launcher invokes bare `DQXGame.exe`) `[COMMUNITY-REPORTED]`.
- **Bootstrap update restarts:** First run of `DQXBoot.exe` commonly self-updates and **exits** (sometimes showing transient `DQ-10009` network error). Relaunching continues cleanly `[COMMUNITY-REPORTED]`. Launcher must **not** treat this first exit as a fatal failure.

---

## 3. Graphics & Multimedia Pipeline

- **Graphics API:** DirectX 9.0c / Shader Model 3.0+ `[CONFIRMED FROM DOCS]`. Both `D3D9 → WineD3D → OpenGL` (reported working on Wine 11.11) and `D3D9 → DXVK → Vulkan` (default in Proton) are viable. Benchmark both in M0.
- **Pre-rendered cutscene pipeline (WMV3 + WMAv2 in ASF):**
  - **Plain Wine 11.11:** `WMReader/Quartz → winegstreamer → asfdemux → avdec_wmv3 + avdec_wmav2 → videoconvert/audioconvert/audioresample → D3D9` `[COMMUNITY-REPORTED]`. Check host elements with `gst-inspect-1.0`.
  - **GE-Proton 11 (`11-1`, `11-19`):** `winegstreamer` **removed**; routes `Quartz → Wine DMO → FFmpeg` (`libavcodec.so.62`) `[CONFIRMED FROM SOURCE]`. Host GStreamer packages do **not** fix GE-Proton 11.
  - **Proton-CachyOS 11 (`11.0-20261204-slr`):** Ships **both** `winegstreamer.dll` (`libgstreamer-1.0.so.0`) and `winedmo.dll` (`libavcodec.so.61`) `[CONFIRMED FROM SOURCE]`.
  - **Legacy GE-Proton 10-34 (`wmp11` workaround — NOT default):** Winetricks `wmp11` installs `wsh57`, setting native-first overrides for `jscript`/`vbscript` which appear to break Wine's MSHTML launcher `[CONFIRMED FROM SOURCE]` / `[HYPOTHESIS]`, forcing users to manually copy `jscript.dll` and `vbscript.dll` back from the runner. Modern Wine 11.11 / Proton-CachyOS 11 / GE-Proton 11 avoid this invasive Microsoft CAB download.
- **Distinct failure diagnosis table:**
  - Crash immediately after login before media/D3D9 loads → WoW64 mode wrong.
  - `Unrecognized 0x33564d57 (WMV3) WINED3DFORMAT` / black opening movie → compressed WMV3 frames hitting D3D9 (decoder/backend mismatch).
  - News images appear with blank text → missing Wine-Gecko / MSHTML scripting break.
  - Blank health-and-safety window → X11 first-map/repaint race ([reproducer](https://github.com/AberrantWolf/dqx-proton-helper/blob/main/repro/first-map/README.md)).

---

## 4. Environment Variable & DLL Override Audit

| Variable / Override | Status | Actual Effect | DQXPenguin Default Policy |
|---|---|---|---|
| `PROTON_USE_WOW64=1` | **Verified essential** | Selects new WoW64 in Proton 10 (`bin-wow64`) / Proton 11 (`WINEARCH=wow64`) `[CONFIRMED FROM SOURCE]` | **Always ON** for Proton 10/11 |
| `LANG=ja_JP.UTF-8` (+ `LC_ALL`) | **Verified useful** | Prevents CP932/Shift-JIS `????` mojibake (requires generated host/SLR locale!) `[CONFIRMED FROM DOCS]` | **ON** when locale exists; warn if missing |
| `WINEDLLOVERRIDES="version=n,b"` | **Required for DragonHook** | Prefers `Game/version.dll` proxy over builtin `version.dll` `[CONFIRMED FROM DOCS]` / `[COMMUNITY-REPORTED]` | **ON only when DQXClarity mode is enabled** |
| `PROTON_USE_XALIA=0` | **Conditional workaround** | Disables Proton gamepad UI helper (`xalia`) reported to crash Deck startup with Clarity `[CONFIRMED FROM SOURCE]` / `[COMMUNITY-REPORTED]` | **Toggleable** (default test on Deck in M0) |
| `PROTON_LOG=1` | **Diagnostic / conditional** | Enables Proton debug log; Ethene claims improved stability `[HYPOTHESIS: timing effect]` | **Toggleable**; do NOT enable silently if logs grow unbounded / leak paths |
| `d3dx9_43=n,b` | **Conditional** | Prefers native D3DX9 helper over builtin | Profile-specific only if M0 reproduces crash |
| `qasf,wmvdecod,wmadmod=n,b` | **Conditional** | Prefers native ASF/WMV/WMA decoders (no-op unless native DLLs installed!) `[CONFIRMED FROM DOCS]` | Profile-specific only; do **not** assume it installs codecs |
| `MESA_VK_WSI_PRESENT_MODE=mailbox` | **Conditional** | Overrides Mesa Vulkan swapchain present mode `[CONFIRMED FROM DOCS]` | Advanced/troubleshooting toggle only |
| `WINE_LARGE_ADDRESS_AWARE=1` | **Redundant in Proton 11** | Already enabled by default in Proton Wine (`virtual.c:5392-5410`) `[CONFIRMED FROM SOURCE]` | Omit on Proton unless explicitly testing non-default |
| `WINE_DISABLE_FAST_ALLOC=1` | **Unverified / cargo-cult** | No implementation found in inspected Proton, Wine 10, or Wine 11 sources `[UNTESTED]` | **Exclude** — do not propagate unverified flags |
| `WINEDEBUG=-all` | **Optional** | Suppresses Wine debug spam | Default for release launches; override on diagnostic runs |

---

## 5. Japanese Locale, Fonts & IME

- **Locale check:** Verify `locale -a | grep -iE '^ja_JP\.utf-?8$'` inside both host (plain Wine) and container (SLR/Flatpak) before advising any user action. Remember SteamOS rootfs is read-only — never tell Steam Deck users to blindly run `locale-gen` without warning.
- **Font selection:** `fakejapanese_ipamona` (via Winetricks) is the best-supported community choice because alternative Japanese fallbacks (`Noto Sans CJK JP`, `Meiryo`) alter font metrics and cause overlapping text/buttons in `DQXConfig.exe` `[COMMUNITY-REPORTED]`.
- **HTML news panels:** Matching `wine-gecko` is needed on plain Wine for `mshtml.dll`/`jscript.dll` news rendering; TLS 1.2 must be enabled `[COMMUNITY-REPORTED]`.
- **IME input:** Enable `TSFを有効にする` inside `DQXConfig.exe` (`Guide` recommendation). Test XWayland vs. native Wayland separately with both `IBus` (`GTK_IM_MODULE=ibus XMODIFIERS=@im=ibus`) and `Fcitx5` (`XMODIFIERS=@im=fcitx`) `[COMMUNITY-REPORTED]` / `[UNTESTED]`.

---

## 6. DQXClarity `v6.9.0` Integration Matrix

| Aspect | Behavior | Compatibility Impact |
|---|---|---|
| **Process topology** | Launch `dqxclarity.exe` **inside the same prefix & active container**; enable `SimultaneousLaunch` so Clarity starts `Boot/DQXBoot.exe` itself | Avoids UMU's `UMU_CONTAINER_NSENTER=1` bug (`#746`) and avoids storing plaintext Square Enix passwords |
| **Optional `/r` autorun** | `dqxclarity.exe /r` invokes normal `Run` flow and minimizes `[CONFIRMED FROM SOURCE]` | Useful for one-click & Steam Deck Gaming Mode launches (still interactive if prompts appear) |
| **DirectLogin mode** | Enables `LocaleHook.dll` (Ctrl+V paste + CP932 hooks) `[CONFIRMED FROM SOURCE]` | **Opt-in only**: persists plaintext passwords + cookies in `user_settings.ini` and `%APPDATA%/dqxclarity/cache/` |
| **Runtime switch cache** | `.NET 9` single-file extracts to `pfx/drive_c/users/steamuser/AppData/Local/Temp/.net/`; DXVK caches in `AppData/Local/dxvk/` | Clear **Clarity-specific** / DXVK caches only on runtime switch (do not blindly nuke unrelated `.net` apps if shared) |
| **Ollama integration** | `POST http://localhost:11434/api/generate` (120 s timeout) `[CONFIRMED FROM SOURCE]` | Recommend `http://127.0.0.1:11434` inside Wine/Proton; host Ollama must remain reachable on shared network namespace; **note:** web pipe timeout is 6 s |
| **Update isolation** | Clarity's `UpdateService` deletes non-preserved files in its directory `[CONFIRMED FROM SOURCE]` | Keep `dqxclarity/` strictly separate from DQXPenguin's install/data directories |
| **Plugin safety** | `english.clpk` ships `textfix.dll` + `textscroll.dll` (Winsock imports) `[CONFIRMED FROM SOURCE]` | Treat `.clpk` packs as executable code; verify hashes when available |

---

## 7. Historical Compatibility & Regression Timeline (2019–2026)

| Date | Event | Outcome / Lesson |
|---|---|---|
| 2019-11-15 | Early Japanese Wine guide | Lutris + GE-Protonified 4.10 + D9VK + WMP10/IE8 (now obsolete) |
| 2023-01-16 | Japanese SteamOS diary | Playable on Deck, IME/login friction |
| 2024-03-21 | DQX 7.0 launch | Windows requirement bump |
| 2024-05-11 | `GE-Proton9-5` | Former preferred DQX cutscene build (obsolete post-7.5/7.6) |
| 2025-08-27 | DQX 7.5.0a | Retrospectively tied to new WoW64 transition |
| 2025-12-10 | DQX 7.6.0b → 7.6.0d | Startup break fixed upstream by Square Enix (Dec 12) + `PROTON_USE_WOW64=1` on `GE-Proton10-26` (Dec 16) |
| 2026-03-23 | `GE-Proton10-34` | Basis for legacy `wmp11` + `jscript`/`vbscript` restore hack |
| 2026-05-12 | JP CachyOS guide | Heroic 2.21.0 + Wine Staging 11.8 + TSF chat working |
| 2026-06-24 | `GE-Proton11-1` | Removed `winegstreamer`, moved to `Quartz → Wine DMO → FFmpeg` |
| 2026-06-25 | **DQX 8.0 launch** | Official storage requirement rose to **48 GB** |
| 2026-06-28/29 | Wine 11.11 trace | Full gameplay + memory-projector FMVs verified (`AberrantWolf/dqx-proton-helper`) |
| 2026-07-22 | `Proton-CachyOS 11.0-20260703-slr` published | Adopted by Ethene (Aug–Nov 2026) as cutscene-fix build without WMP11 |
| 2026-10-19 | JP Ubuntu Studio 26.04 diary | Trial + individual V5–V7 + V8 expansion installed and played via Lutris |
| 2026-11-25 | DQX 8.1.2 | Current latest patch at cutoff |
| 2026-12-14–16 | `GE-Proton11-19`, `dqxclarity v6.9.0`, `Proton-CachyOS 11.0-20261204-slr` | Current latest builds — **jointly `[UNTESTED]`** |

---

## 8. Minimal Reproducible Baseline Configurations (`[COMMUNITY-REPORTED]`, `[UNTESTED]` by us)

### Profile A — Plain Wine 11.11 (Desktop Reference)
- Runtime: Wine `11.11` or Wine-Staging `11.11` (`WINEARCH=wow64` on multilib; `win64` on pure new-WoW64).
- Dependencies: `ja_JP.UTF-8`, `winetricks -q fakejapanese_ipamona`, matching `wine-gecko`, host GStreamer (`asfdemux`, `avdec_wmv3`, `avdec_wmav2`, `videoconvert`, `audioconvert`, `audioresample`).
- Graphics: WineD3D (test DXVK separately).
- Launch: `cd "$WINEPREFIX/drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X/Boot"` with `WINEPATH='C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game'` and `LANG=ja_JP.UTF-8 wine DQXBoot.exe`.

### Profile B — UMU + Proton-CachyOS `11.0-20260703-slr-x86_64` (Ethene Nov 2026 Preferred)
- Env: `PROTON_USE_WOW64=1 LANG=ja_JP.UTF-8 GAMEID=umu-default PROTON_VERB=waitforexitandrun` (add `WINEDLLOVERRIDES="version=n,b"` when running DQXClarity; test `PROTON_USE_XALIA=0` on Steam Deck; test whether `d3dx9_43`/`qasf,wmvdecod,wmadmod` and `PROTON_LOG=1` are genuinely needed!).

### Profile C — UMU + GE-Proton `11-1` / `11-19`
- Env: `PROTON_USE_WOW64=1 LANG=ja_JP.UTF-8 GAMEID=umu-default PROTON_VERB=waitforexitandrun` (uses `Wine DMO → FFmpeg`; evaluate before any WMP hack).

---

## 9. Controller & Steam Deck / Gaming Mode

- **Gamepad modes:** `DQXConfig.exe` supports XInput (12-button) and DirectInput (16-button); configure Steam Input as Standard Gamepad (XInput) + right trackpad as mouse + rear/trackpad click for launcher dialogs and OSK access.
- **Note on remapping:** Oct 2026 JP report noted button-assignment quirkiness inside `DQXConfig.exe` (buttons switching tabs). Document preset recommendations.
- **Gamescope multi-window hazard:** Valve [`gamescope #437`](https://github.com/ValveSoftware/gamescope/issues/437) documents focus/window-selection bugs when multiple windows exist (`DQXClarity` + `DQXBoot` + `DQXLauncher` + `DQXTitle` + `DQXGame`). **Policy:** Always perform initial install, patching, and Clarity setup in **Desktop Mode** on AC power; use `SimultaneousLaunch` + `/r` minimize in Gaming Mode once validated.
- **Target display & FPS:** `1280×720` (Deck native `1280×800`), 30 FPS (battery) or 60 FPS (responsiveness) in `DQXConfig.exe`. Do **not** cite Windows-on-Deck benchmarks as Proton performance numbers; measure real SteamOS metrics in M0/M3.
