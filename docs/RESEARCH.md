# Primary Research Dossier — DQXPenguin

**Research cutoff:** December 19, 2026  
**Scope:** Static source audits, official documentation verification, HTTP/ZIP/PE artifact inspection, and English + Japanese community compatibility research.  
**Experimental runtime status:** **No game executables, installers, DQXClarity binaries, or authentication requests were executed in this session.**

---

## 1. Workspace & Host Environment Baseline

**[CONFIRMED FROM SOURCE]**

- Repository: `/home/smilebomb/.t3/projects/dqxpenguin` at initial commit `312de8b` (`README.md`, `assets/icon.svg` only; clean git tree).
- **UnverumLinux ("Universal Will Launcher") Audit `[CONFIRMED FROM SOURCE]`:** Inspected `/home/smilebomb/Documents/Projects/UnverumLinux` (HEAD `a048f7f`, tag `v1.2.0`).
  - **Overview:** Native Linux UE4/UE5 mod manager (`unverum-linux`, app ID `app.unverum.linux`) built with Tauri v2 + React 19 + TypeScript + Tailwind v4 + Bun + Rust edition 2021. **No `LICENSE` file** in the repo and no `license` field in `Cargo.toml`/`package.json` (confirm reuse terms with user before copying any code verbatim vs. clean-room reimplementation). AppImage-only CI on `ubuntu-22.04` (`NO_STRIP=true`, `SHA256SUMS.txt`, tag-vs-manifest sync check, draft GitHub Release via `softprops/action-gh-release@v2`).
  - **Patterns & crates worth carrying forward into M1 `dqxpenguin-core`:**
    - Crates: `reqwest` (`default-features = false`, `["json", "stream", "rustls-tls"]`), `tokio`, `serde`/`serde_json`, `futures-util`, `walkdir`, `zip` (`default-features = false`), `dirs`, `uuid`, `chrono`, `regex` (plus `sha2` and `oo7`, which UnverumLinux lacks).
    - `src-tauri/src/host_env.rs`: `APPIMAGE_POLLUTED_ENVS` scrubbing + `clean_external_command` restoring `APPIMAGE_ORIG_LD_LIBRARY_PATH` (essential when invoking `umu-run`/`wine`/`xdg-open` from AppImage), zero-spawn `find_in_path` / `find_bundled_or_path`.
    - `src-tauri/src/launcher.rs`: `SpawnSpec` + `ProcessRunner` trait (`OsProcessRunner` / `FakeRunner`) separating pure launch construction from host execution for CI testing; early-exit stderr capture (`last_launch.log`, 4 × 100 ms `try_wait()` poll); `wrap_with_tools` explicit `argv` chaining; `parse_extra_env`; `inspect_game_health` case-conflict & `MetadataExt::dev()` checks.
    - `src-tauri/src/steam.rs`: `discover_steam_roots` (native/Flatpak/Snap deduped via `fs::canonicalize`), `parse_steam_library_folders`, `discover_proton_candidates` (`compatibilitytools.d` + `/usr/share/steam/compatibilitytools.d`), zero-dependency VDF parsing helpers.
    - `src-tauri/src/mods/archives.rs` & `mods.rs`: `extract_safely_via_staging` + `verify_staged_tree` (`WalkDir::follow_links(false)`, rejecting symlinks + canonical root check), `safe_remove_mod_dirs_within`, streaming download stall timeout (60 s).
    - `src-tauri/src/storage.rs` & `models.rs`: Atomic `state.json.tmp` → `.bak` → rename + `tokio::sync::Mutex` serialization + panic-recovering `AppState` with injectable test path; `deserialize_optional_nullable` three-state patch helper.
    - `src-tauri/src/desktop.rs`: `$APPIMAGE`-aware `.desktop` installation, `write_if_changed`, `gtk-update-icon-cache` / `update-desktop-database` / `kbuildsycoca6`.
  - **Pitfalls NOT to carry forward:**
    - Tauri v2 / React 19 / Bun frontend (confirmed **Rust + `iced`** instead) and core-coupled single-crate layout.
    - `sh -c <full_cmd>` in `ResolvedMode::CustomCommand` (violates zero-shell-interpolation rule).
    - Missing SHA-256/SHA-512 download verification, silent `enclosed_name() == None` skip in `extract_zip`, missing zip-bomb size/count/ratio limits, external `7z`/`unrar` shelling out, missing `sync_all()` fsync before rename, silent `unwrap_or_default()` on double-corrupted state, unescaped `Exec=` in `.desktop`.
    - Steam-owned `sniper` prefix coupling, `localconfig.vdf` mutation, EAC bypass, and missing `/.flatpak-info` sandbox detection.
- **Host Environment Snapshot `[EXPERIMENTALLY VERIFIED]`** (read-only inspection, CachyOS `x86_64`, kernel `7.3.9-2-cachyos`):
  - **Wine:** `wine-11.23` pure new-WoW64 (`/usr/lib/wine/{i386-windows,x86_64-unix,x86_64-windows}`, no 32-bit Unix dir). **No system `/usr/share/wine/gecko` or `mono`.**
  - **UMU & Proton:** `umu-launcher 1.4.3` (Python `3.14.10`; `~/.local/share/umu/steamrt4` already cached), `proton-cachyos-slr` (`cachyos-11.0-20261204-slr` at `/usr/share/steam/compatibilitytools.d/proton-cachyos-slr` and `~/.local/share/Steam/compatibilitytools.d/Proton-CachyOS Latest`), `GE-Proton11-17-x86_64`, `DW-Proton Latest`.
  - **Media / Tools:** All 6 host GStreamer elements OK (`asfdemux`, `avdec_wmv3`, `avdec_wmav2`, `videoconvert`, `audioconvert`, `audioresample`); `winetricks 20260125-2`, `protontricks 1.14.1-1`, `gamescope 3.17.1-1`, `flatpak`, `rustc`, `cargo`, `node`, `git`, `curl`, `python3`, `steam`. Not installed: `dotnet`, `ollama`.
  - **GPU & Storage:** AMD Radeon RX 9070 XT (`Navi 48`, dGPU) + AMD Radeon 610M (`Granite Ridge`, iGPU), Vulkan `1.4.370`; **911 GiB free** on `/home`.
  - **Locale gap:** **`ja_JP.UTF-8` is currently MISSING** on the host.
- **AYN Thor Handheld Note `[CONFIRMED FROM DOCS]`:** User owns an **AYN Thor** (dual-screen clamshell running **Android 13 / ARM64**, Snapdragon 8 Gen 2 or 865) and no Steam Deck. Out of scope for the native x86_64 Linux launcher. Local handheld-layout & Gamescope testing will use nested `gamescope 3.17.1` (`1280×800`), with real Steam Deck validation deferred to external/community beta testers.

---

## 2. Dragon Quest X Online Client & Distribution (EN & JA Sources)

### 2.1 Current Official Product Line (December 2026)

**[CONFIRMED FROM DOCS]**

| Product / Patch | Release Date | Notes / Identifiers | Source |
|---|---|---|---|
| Version 7.0 (*未来への扉とまどろみの少女*) | 2024-03-21 | All-In-One 1–7 released concurrently | [Hiroba V7 Topic](https://hiroba.dqx.jp/sc/topics/detail/252a3dbaeb32e7690242ad3b556e626b/) |
| Expanded Free Trial (V1–V4.4) | 2025-08-28 | Replaces legacy trial; requires new installer | [Hiroba 体験版大改修](https://hiroba.dqx.jp/sc/topics/detail/084a8a9aa8cced9175bd07bc44998e75/) |
| Version 8.0 (*時空の迷い子たち*) | 2026-06-25 | Digital-only standalone + All-In-One 1–8; **48 GB** storage req | [Hiroba V8 Topic](https://hiroba.dqx.jp/sc/topics/detail/a19883fca95d0e5ec7ee6c94c6c32028/) |
| Version 8.1 / 8.1.0b | 2026-10-16 | Major update | [Hiroba V8.1 News](https://hiroba.dqx.jp/sc/news/detail/b4892f808f9efbd561cecbfbec3ad20d/) |
| Version 8.1.2 | 2026-11-25 | Latest verified update prior to cutoff | [Hiroba V8.1.2 News](https://hiroba.dqx.jp/sc/news/detail/fa183ba81b8f82c988245d8d4e701366/) |

Legitimate paid digital retailers (December 2026, [Hiroba Sale Announcement 2026-12-16](https://hiroba.dqx.jp/sc/topics/detail/2b1905b5d4641830901acf76c957cfb1/)):
- **All-In-One 1–8:** Square Enix e-STORE [`SEDL-1341`](https://store.jp.square-enix.com/estore/g/gSEDL-1341) · Amazon JP [`B0H4XX5YRC`](https://www.amazon.co.jp/dp/B0H4XX5YRC/)
- **Version 8 standalone:** Square Enix e-STORE [`SEDL-1321`](https://store.jp.square-enix.com/estore/g/gSEDL-1321/) · Amazon JP [`B0G6JM94F1`](https://www.amazon.co.jp/dp/B0G6JM94F1/)
- Rakuten Books also listed as an official retailer. Registration code (entitlement) and installer files are separate.

### 2.2 Free Trial Installer (`DQXInstaller_ft.zip`) Inspection

**[CONFIRMED FROM SOURCE]** Direct HTTP + byte-range (`206 Partial Content`) inspection of `https://download.dqx.jp/dqlaunc/DQXInstaller_ft.zip` ([Official Windows Trial Guide](https://hiroba.dqx.jp/sc/public/playguide/wintrial_1_normal/)):

| Property | Value |
|---|---|
| HTTP Status | `200 OK` (no authentication required) |
| `Content-Length` | `2,980,288,520` bytes (2.980 GB / 2.776 GiB) |
| `Last-Modified` | `2025-08-21T11:24:57Z` |
| `ETag` | `"2124b4ff10389c5954ed057113ff37a4:1756238254.743275"` |
| `Server` | `AkamaiNetStorage` (`Accept-Ranges: bytes`) |
| ZIP Entries | 19 entries, `2,992,980,080` bytes uncompressed |
| `dvi.txt` (CP932) | `ドラゴンクエストＸ オンライン 体験版`, Product Code `J252ACW_001_D01`, Creation Date `2025/06/13`, Master Disc `1.00` |

Archive tree:
```text
DQX_Trial_Installer/
├── DQXInstaller_ft.exe      (3,807,048 bytes, PE32 i386, custom TrialInstallLauncher)
├── dvi.txt                  (CP932 metadata)
└── Bin/
    ├── 1.0/                 (DQXInstaller.exe 2,004,522,248 B, DQXVer1.unins.iss — NO install .iss!)
    ├── 2.0/                 (DQXVer2Installer.exe 305,265,656 B, .ins.iss + .unins.iss)
    ├── 3.0/                 (DQXVer3Installer.exe 286,292,280 B, .ins.iss + .unins.iss)
    └── 4.0/                 (DQXVer4Installer.exe 393,089,104 B, .ins.iss + .unins.iss)
```

- **Installer framework:** Custom Square Enix wrapper (`TrialInstallLauncher`) driving **InstallShield Setup Player** packages (`data1.cab`, `data1.hdr`, `data2.cab`, `setup.inx`; `.iss` declares `[InstallShield Silent] Version=v7.00`). Wrapper strings reference `/s /f1"<response>" /f2"<log>"`, but Version 1 ships **only an uninstall `.iss`**. Unattended install is `[UNTESTED]`; keep the wrapper interactive and preserve directory layout.
- **Default install path & layout:** `C:\Program Files (x86)\SquareEnix\DRAGON QUEST X` containing `Boot/{DQXBoot.exe, DQXLauncher.exe, DQXTitle.exe, DQXUpdater.exe}` and `Game/{DQXGame.exe, DQXConfig.exe, DQXOffline.exe}`.
- **PE architecture (bundled V1 cabinet, timestamp `2013-08-05`):** All 6 core binaries (`DQXBoot.exe`, `DQXLauncher.exe`, `DQXConfig.exe`, `DQXGame.exe`, `DQXTitle.exe`, `DQXUpdater.exe`) are **PE32 Intel i386 (32-bit)**. Note: post-update December 2026 patched PE headers remain `[UNTESTED]` directly, though 2025 Proton logs and June 2026 Wine traces support continued 32-bit execution.
- **Registry keys referenced:** `SOFTWARE\SquareEnix\DRAGON QUEST X` (`TitleName`), `Software\Microsoft\Windows\CurrentVersion\Uninstall\`, `SOFTWARE\Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall\` (`DisplayIcon`).
- **Product GUIDs (V1–V4):**
  - V1: `{300DCC8E-BE61-4FB5-B9D8-FDA19E3AAA38}`
  - V2: `{4FD779A0-9CAE-4A36-A33E-EB01DA36537E}`
  - V3: `{1D79B85A-17B7-40E0-94ED-791572CB082E}`
  - V4: `{B6A99A93-03DB-49EB-8F04-78AA22D571EC}`
  - V5–V8 GUIDs and full post-install registry diff: `[UNTESTED]`.

### 2.3 Official Requirements, Storage & Account Rules

**[CONFIRMED FROM DOCS]**
- System requirements ([Official Windows Requirements](https://hiroba.dqx.jp/sc/public/playguide/guide_1_1_win/), [June 2, 2026 Notice](https://hiroba.dqx.jp/sc/topics/detail/5bf8aaef51c6e0d363cbe554acaf3f20/)): DirectX 9.0c+, Shader Model 3.0+, DirectSound audio, min 1280×720 32-bit color, **48 GB free disk space** (raised from 40 GB on 2026-06-25 regardless of whether V8 is owned). Planning headroom: **60–70 GB** (trial ZIP + extraction + prefix + runtimes + update staging).
- Input ([Official Config Guide](https://hiroba.dqx.jp/sc/public/playguide/guide_2_1_win/)): XInput (12-button) & DirectInput (16-button); `TSFを有効にする` switches from IMM32 to Windows Text Services Framework for Japanese IME. `DQXConfig.exe` imports `XINPUT1_3.dll`; `DQXLauncher.exe` loads `DINPUT8.dll`, `d3d9.dll`, `mshtml.dll`, `jscript.dll`.
- Trial accounts: Registered Square Enix Account vs. Easy Play (`かんたんプレイ`, [Guide](https://hiroba.dqx.jp/sc/public/playguide/wintrial_1_kantan/)). Easy Play data is local and **permanently lost** if the prefix/Documents folder is wiped before converting to a Square Enix account.
- Geographic access & ToS: Official [FAQ 63931](https://support.jp.square-enix.com/faqarticle.php?id=2620&kid=63931&la=0) states DQX is Japan-domestic; **[COMMUNITY-REPORTED]** Japan and US connect directly while other regions require VPN during gameplay (not patching). [Login Restriction FAQ 57682](https://support.jp.square-enix.com/faqarticle.php?c=4&id=450&kid=57682&la=0&ret=faqtop&sc=0) warns suspicious/shifting IPs trigger account locks; OTP mitigates locks.
- Anti-cheat: `[UNTESTED]` No authoritative evidence of a kernel anti-cheat driver was found; Square Enix actively enforces against automation/RMT ([Nov 5, 2026 Report](https://hiroba.dqx.jp/sc/topics/detail/e8aac01231200e7ef318b9db75c72695/)).

### 2.4 Key English & Japanese Community Sources

| Source | Date / Rev | Key Findings | Tag |
|---|---|---|---|
| [AberrantWolf/dqx-proton-helper](https://github.com/AberrantWolf/dqx-proton-helper/tree/6ace0e35349ad44e1a26b3d5fdf2f0a72a31ca6e) | 2026-11-07 (`6ace0e35...`) | Wine 11.11 (new WoW64) + WineD3D + host GStreamer (`asfdemux`/`avdec_wmv3`/`avdec_wmav2`) + `fakejapanese_ipamona` + Gecko + `WINEPATH` runs install, ~30 GB patch, login, gameplay, and in-game memory-projector FMVs without Steam, DXVK, or WMP11. Documents `UI-SCALING.md`, `MOVIES.md`, X11 `first-map` reproducer. License: Unlicense. | `[COMMUNITY-REPORTED]` |
| [Ethene Wiki: Linux Installation](https://ethene.wiki/wiki/Linux_Installation?oldid=22248) | 2026-11-26 (rev `22248`) | Prefers `proton-cachyos-11.0-20260703-slr-x86_64` (`GE-Proton11-1` also works), `PROTON_USE_WOW64=1`, `PROTON_LOG=1`, `LANG=ja_JP.UTF-8`, `version=n,b`, optional `PROTON_USE_XALIA=0`. Notes `.NET 9.0` no longer needed; recommends clearing `Temp/.net/` & `AppData/Local/dxvk/` when switching Proton versions. License: CC BY-SA 4.0. | `[COMMUNITY-REPORTED]` |
| [@jmctune Steam Deck script](https://gist.github.com/jmctune/6322356f5bdb7bb00ca39cc0fa84546f) | Created 2025-12-30, updated 2026-10-30 | Interactive `whiptail` script pinning `GE-Proton10-26`, downloading `DQXInstaller_ft.zip` and `dqxclarity/releases/latest/download/dqxclarity.zip`, walking through manual Steam non-Steam shortcut re-targeting. | `[CONFIRMED FROM SOURCE]` |
| Hiroba Japanese Diary (Ubuntu Studio 26.04 + Lutris) | 2026-10-19 | Installed trial (V1–V4) + individual V5–V7 from DVD + V8 digital into one prefix under Wayland/KDE 6.6.6/Ryzen 7 5700U. Bulk install over trial failed; individual installers succeeded. Used IBus (`GTK_IM_MODULE=ibus`, `XMODIFIERS=@im=ibus`). ([Pt1](https://hiroba.dqx.jp/sc/diary/383008702471/view/8657093/), [Pt2](https://hiroba.dqx.jp/sc/diary/383008702471/view/8657101/), [Pt3](https://hiroba.dqx.jp/sc/diary/383008702471/view/8657109/), [Pt4](https://hiroba.dqx.jp/sc/diary/383008702471/view/8657119/)) | `[COMMUNITY-REPORTED]` |
| [me.ruruna.net: DQXをLinuxで起動する方法](https://me.ruruna.net/posts/dqx%E3%82%92linux%E3%81%A7%E8%B5%B7%E5%8B%95%E3%81%99%E3%82%8B%E6%96%B9%E6%B3%95/) | 2026-05-12 | CachyOS + Heroic 2.21.0 + Wine Staging 11.8 + KDE 6.6.4 Wayland. Recommends enabling TSF for Japanese in-game chat. | `[COMMUNITY-REPORTED]` |
| [Valve Proton #9307](https://github.com/ValveSoftware/Proton/issues/9307) | 2025-12-13 / 12-16 | Logs confirm `DINPUT8.dll`, `d3d9.dll`, `mshtml.dll`, `jscript.dll`. Dec 16 reply shows `PROTON_USE_WOW64=1` on `GE-Proton10-26` bypassed post-7.6 startup crash. | `[COMMUNITY-REPORTED]` |
| [Reddit r/linux_gaming cutscene thread](https://www.reddit.com/r/linux_gaming/comments/1t3nfii/dragon_quest_x_crashes_on_all_cutsenes_proton/) | 2026-05 | Separate cutscene crashes vs. Version 7 zone-entry crashes; origin of `WINE_DISABLE_FAST_ALLOC=1` / `MESA_VK_WSI_PRESENT_MODE=mailbox` recipes. | `[COMMUNITY-REPORTED]` |
| [すけログ Linux DQX guide](https://www.suke-blog.com/dqx-with-wine/) | 2019-11-15 (upd 2025-03) | Historical Wine/GE-Protonified 4.10 baseline (obsolete WMP10/IE8/D9VK). | `[COMMUNITY-REPORTED]` |
| [dq10.news Steam Deck benchmark](https://dq10.news/48346) | — | **Caveat:** Measured under Windows on Deck after SteamOS hurdles — do **not** cite as Proton FPS data. | `[COMMUNITY-REPORTED]` |

---

## 3. DQXClarity (`v6.9.0`) & `dqx-translation-project` Audit

### 3.1 Release & Build Graph

**[CONFIRMED FROM SOURCE]** `main` and tag [`v6.9.0`](https://github.com/dqx-translation-project/dqxclarity/releases/tag/v6.9.0) resolve to commit [`618c48bdcdcd554011f8b6de2f23effa3e940159`](https://github.com/dqx-translation-project/dqxclarity/commit/618c48bdcdcd554011f8b6de2f23effa3e940159) (published `2026-12-15T01:44:28Z`). Release workflow moves the tag after updating `version.update`; `english.clpk` updates **independently** (inspected asset dated `2026-12-19T13:32:24Z`).

| Artifact | Bytes | SHA-256 |
|---|---:|---|
| `dqxclarity.zip` | `50,454,967` | `765bdad5a2f5db9733cb2242e78b4840cde5ca1467436dbe31c2fe9ae3ab7a79` |
| `english.clpk` | `12,353,843` | `f8e7df8833ad2734c7199c0bfa4241baddb046967bf508efffa040b81d9c17da` (ZIP payload: `a6f3b6b61c15723e3e6d534dd7700b4066eee891dfa97c7ab8f0d8e74cb007fa`) |
| `DqxClarity/native/version.dll` | `171,008` | `3d8e1effc07bf650487f6f35996c2ff9c555eaef96f62defc30d014a2a4db84e` |

- ZIP layout (3 files only): `dqxclarity/dqxclarity.exe` (112,352,342 B, PE32+ x86-64 GUI, 214-entry .NET bundle v6.0), `dqxclarity/version.update` (6 B), `dqxclarity/misc_files/clarity_dialog.db` (5,689,344 B).
- `DqxClarity.csproj`: `net9.0-windows`, embedded `Microsoft.NETCore.App 9.0.23`, `win-x64`, `--self-contained true`, `-p:PublishSingleFile=true`, **no trimming**.
- Direct NuGet packages: Avalonia / Desktop / Themes.Fluent / Controls.DataGrid `11.2.3`, CommunityToolkit.Mvvm `8.4.0`, HtmlAgilityPack `1.11.72`, Microsoft.Data.Sqlite `9.0.4`, ClosedXML `0.105.0`, SkiaSharp `2.88.9` (transitive/manifest).
- **Why `AppData/Local/Temp/.net/` appears:** `IncludeNativeLibrariesForSelfExtract` extracts `av_libglesv2.dll`, `libHarfBuzzSharp.dll`, `libSkiaSharp.dll`, and `e_sqlite3.dll` under `%TEMP%\.net` ([Microsoft Single-File Docs](https://learn.microsoft.com/en-us/dotnet/core/deploying/single-file/overview)). No separate .NET 9 runtime install is needed in Wine.
- **No external script runtimes:** No active invocation of Python, PowerShell, AutoHotkey, Frida, or `pymem`.
- **Rendering:** `Program.cs` explicitly configures `Win32RenderingMode.Software` + `UseSkia` for Wine/Proton compatibility.

### 3.2 Native Components & Dual Translation Architecture

**[CONFIRMED FROM SOURCE]**

| Binary | Arch | Origin / Source | Role |
|---|---|---|---|
| `dqxclarity.exe` | x64 | `DqxClarity/` (C#/.NET 9) | UI, SQLite cache, 10 translation providers, auth, updates, pipe server |
| `Game/version.dll` | x86 | Prebuilt [`DqxClarity/native/version.dll`](https://github.com/dqx-translation-project/dqxclarity/blob/618c48bdcdcd554011f8b6de2f23effa3e940159/DqxClarity/native/version.dll) (source/author/license unknown) | **DragonHook:** loose-file mod loader (`Game/mods`), `dh_plugin_init` plugin loader, D3D9 present hook strings. No RPC to Clarity. |
| `Game/mods/plugins/textfix.dll` | x86 | Inside `english.clpk` (`95fc12bc...`) | Language-pack plugin (`user32`, `gdi32`, `kernel32`) |
| `Game/mods/plugins/textscroll.dll` | x86 | Inside `english.clpk` (`f8dfda93...`) | Language-pack plugin (`kernel32`, `msvcrt`, `user32`, `ws2_32` — contains local HTTP diagnostic string `127.0.0.1:47615`) |
| `misc_files/PacketWarden.dll` | x86 | `DqxClarity/native/PacketWarden.cpp` + `WebJsonHook.inl` | **Live translation:** hooks `ParseNetworkPacket`, talks synchronously over Win32 pipes `\\.\pipe\dqxclarity` (1 MiB framing, no deadline) and `\\.\pipe\dqxclarity_web` (6,000 ms timeout) |
| `misc_files/LocaleHook.dll` | x86 | `DqxClarity/native/LocaleHook.c` | CP932/0x0411 locale emulation + Ctrl+V Unicode paste (`imm32`, ASCII fallback); injected during DirectLogin |
| `misc_files/wanakana.dll` | x64 | `DqxClarity/native/wanakana/` (Rust cdylib) | Kana→romaji (`VCRUNTIME140.dll`, has fallback if missing) |

Key source-confirmed behaviors:
- **64 packet types** in `Packets/Types/`; SQLite (`clarity_dialog.db`) caches translations keyed by language (`dialog`, `quests`, `walkthrough`, `story_so_far`); default wrap 46 chars × 3 lines.
- **10 translation backends (`BackendFactory.cs`):** `deepl`, `google`, `googlefree`, `googletranslatepa`, `chatgpt`, `openaicompat`, `libretranslate`, `yandex`, `ollama` (`http://localhost:11434/api/generate`, 120 s timeout, default `llama3`, `keep_alive: 1h`, `temperature: 0.1`), `echo`/`none`. Note: `TranslationUpdater.cs` still downloads fallback JSON/custom-translations from GitHub unless bundled in the pack, so Ollama alone does not make startup 100% offline.
- **Launch modes (`SettingsViewModel.cs`):** `SimultaneousLaunch` (starts `Boot/DQXBoot.exe` — zero credentials stored in Clarity), `DirectLogin` (posts HTTPS forms to `dqx-login.square-enix.com`, supports OTP, enables `LocaleHook.dll`), or passive `WatchLoop` (500 ms polling). CLI flag `/r` (`ConfigService.HasAutorunFlag`) auto-runs the ordinary Run flow and minimizes.
- **Plaintext credential exposure:** `ConfigService.SavePlayer` saves up to 4 Square Enix usernames/passwords (`playerN_username`, `playerN_password`) and all translation API keys in **plaintext** inside `user_settings.ini`; cookies are serialized under `%APPDATA%/dqxclarity/cache/`.
- **Integrity & destructive paths:**
  - `ClpkFormat.cs` (`CLPK` magic + JSON header + ZIP); `ApplyUpdateAsync` checks `sha` only if present/nonempty; initial catalog downloads and local imports skip digest check; **no publisher signature**.
  - `RebuildGameModsFromActive` recursively **clears `Game/mods`** on add/toggle/update/folder change.
  - `RefreshSupportDllIfStale` overwrites any `Game/version.dll` whose SHA-256 differs from embedded copy (no ownership check).
  - `UpdateService` deletes non-preserved files in Clarity's directory on self-update.
  - `PatchService` (`PatchLauncher`, `PatchConfig`) overwrites `Boot/DQXLauncher.exe` and `Game/DQXConfig.exe` from sibling `releases/latest` with no hash pin or local backup.

### 3.3 All 18 `dqx-translation-project` Repositories & License Audit

**[CONFIRMED FROM SOURCE]** `dqxclarity` returns GitHub `NOASSERTION` because it uses **DON'T BE A DICK PUBLIC LICENSE v1.2 (Dec 2023)** (non-OSI, explicitly forbids copying+renaming, hidden harmful changes, and *redistribution intended to profit, including donations*). The other **17** public repos have **no repository-wide license** (`license: null`). Narrow exceptions: `dqx_translations/custom_checks/*/setup.py` (`GPLv3+`), `lib/JSON.ahk` in `ahkmon`/`dqx-send-to-chat` (`WTFPL`), `dqx_dat_dump/tools/dump_etps/dqxcrypt/LICENSE` (`MIT`). `dqx_en_config` and `dqx_en_launcher` contain Square Enix-copyrighted executables modified via bundled `ResourceHacker.exe` (`© Angus Johnson 1999-2019`). Full commit snapshot table is recorded in `/tmp/dqx-research-clarity/DQXClarity-audit-2026-12-19.md` (not duplicated verbatim here; summary in [`docs/UPSTREAM.md`](UPSTREAM.md)).

### 3.4 Notable `dqxclarity` Linux/Wine Issues & PRs

- [`#531`](https://github.com/dqx-translation-project/dqxclarity/issues/531): `5.25.0` on `GE-Proton10-34` — live dialogue worked while menus stayed Japanese; resolved with multiple changes including `WINEDLLOVERRIDES="version=n,b"`. `[COMMUNITY-REPORTED]`
- [`#583`](https://github.com/dqx-translation-project/dqxclarity/pull/583): Reported DragonHook shutdown crashes and unavailable source (closed unmerged; maintainer noted fix forthcoming; `v6.9.0` hash differs). `[CONFIRMED FROM DOCS/ISSUES]`
- [`#187`](https://github.com/dqx-translation-project/dqxclarity/issues/187): Historical Python/`pymem` Linux discussion (superseded by C#/native rewrite).
- [`#522`](https://github.com/dqx-translation-project/dqxclarity/pull/522), [`#524`](https://github.com/dqx-translation-project/dqxclarity/pull/524), [`#554`](https://github.com/dqx-translation-project/dqxclarity/pull/554): DragonHook introduction and UI state.
- [`#517`](https://github.com/dqx-translation-project/dqxclarity/issues/517): Local LLM discussion.
- Zero `cross-platform` matches; `macos` and `avalonia` hits were dependency-bot bumps only.

---

## 4. Compatibility Runtimes, `XIVLauncher.Core` & Flatpak Research

### 4.1 Verified Upstream Releases (December 2026)

**[CONFIRMED FROM SOURCE]**

| Project | Latest Tag / Commit | Published | Size / Verified Digests | License |
|---|---|---|---|---|
| [UMU Launcher](https://github.com/Open-Wine-Components/umu-launcher/releases/tag/1.4.4) | `1.4.4` (`cf3d1b10...`) | 2026-07-25 | zipapp `430,080` B · SHA-256 `eb590691841f7fad3fc3ad8fd5db4ccb87849fe7948e62b28ece7a4ee48cc851` | GPLv3 |
| [GE-Proton](https://github.com/GloriousEggroll/proton-ge-custom/releases/tag/GE-Proton11-19) | `GE-Proton11-19` (`ba902cca...`) | 2026-12-14 | `599,002,993` B · SHA-256 `84f8a906b3bf0597489050ddc709f205ba13668debeb412e26c921675b877f9f` · SHA-512 verified | BSD-3-Clause + mixed |
| [Proton-CachyOS](https://github.com/CachyOS/proton-cachyos/releases/tag/cachyos-11.0-20261204-slr) | `cachyos-11.0-20261204-slr` (`e4b9e4a2...`) | 2026-12-16 | `349,527,564` B · SHA-256 `16c7ce58c51379210e80c6ea90df688b86bcae7bfe3824acf7d558446a2b5cf9` · SHA-512 verified | BSD-3-Clause + mixed |
| [Valve Proton](https://github.com/ValveSoftware/Proton/releases/tag/proton-11.0-3) | `proton-11.0-3` (`e78e1232...`) | 2026-11-24 | — | BSD-3-Clause + mixed |
| Wine / Wine-Staging | `11.11` baseline (`f6c044e1...` / `4d000a90...`); `12.0-rc3` dev | 2026 | — | LGPL-2.1-or-later |
| [XIVLauncher.Core](https://github.com/goatcorp/XIVLauncher.Core/releases/tag/1.4.0) | `1.4.0` (`06c32980...`) | 2026-04-08 | `.NET 10`, ImGui (`Hexa.NET.ImGui 2.2.9`), SDL3 (`Hexa.NET.SDL3 1.2.16`) | GPLv3 |
| [XLM](https://github.com/Blooym/xlm/releases/tag/v0.4.0) | `v0.4.0` (`242ce078...`) | — | Rust Steam compat-tool wrapper | AGPLv3 |

### 4.2 Key UMU & Proton Findings

**[CONFIRMED FROM SOURCE]**
- **Steam Runtime 4 (`4183110`):** Both `GE-Proton11-19` and `Proton-CachyOS 11.0-20261204-slr` require `"require_tool_appid" "4183110"` (`steamrt4`), **not** `sniper` (`steamrt3` / `1628350`). UMU downloads and SHA-256-verifies runtimes from `repo.steampowered.com` into `~/.local/share/umu/`.
- **Zipapp requires host Python 3.10+:** `umu-launcher-1.4.4-zipapp.tar` starts with `#!/usr/bin/env python3` and bundles Python libraries (`Xlib`, `urllib3`, `six`, `truststore`) — **not** a Python interpreter.
- **Zero DQX entries:** Checked `umu-database.csv`, live API (`1,211` entries), `umu-protonfixes` (`d16426b3...`), and embedded CSVs (`SHA-256 0e9feb86...`, 1,222 lines) — **no DQX Online entry or fix exists**.
- **Proton verbs:** `waitforexitandrun` runs `wineserver -w` first (blocks if game already running); `run` skips that wait; `runinprefix` skips prefix init and invokes Wine directly.
- **Container re-entry (`UMU_CONTAINER_NSENTER=1`):** Calls `steam-runtime-launch-client` (5×1 s retries; silently falls back to wrapped launch if discovery fails!). Open bug [`umu-launcher #746`](https://github.com/Open-Wine-Components/umu-launcher/issues/746) shows numeric `GAMEID` overwrites `STEAM_COMPAT_APP_ID` in `umu-protonfixes`, breaking re-entry on `GE-Proton11-13+`.
- **Media stack divergence:**
  - `GE-Proton11-1` (2026-06-24) and `11-19` removed `winegstreamer` → `Quartz → Wine DMO → FFmpeg` (`libavcodec.so.62`). Note: `11-19` is a hotfix for patches accidentally omitted from `11-18`.
  - `Proton-CachyOS 11.0-20261204-slr` ships **both** `winegstreamer.dll` (`libgstreamer-1.0.so.0`) **and** `winedmo.dll` (`libavcodec.so.61`).
  - `Proton-CachyOS 11.0-20260703-slr` (published 2026-07-22) followed May WMA seeking fixes and July GStreamer GLib checks.

### 4.3 `XIVLauncher.Core` 1.4.0 Lessons

**[CONFIRMED FROM SOURCE]**
- Stack: C# / `.NET 10`, `Hexa.NET.ImGui 2.2.9`, `Hexa.NET.SDL3 1.2.16` (no longer SDL2/Veldrid), `Config.Net 4.19.0`, `KeySharp 1.0.5`, `Serilog 4.3.0`.
- `CompatibilityTools.cs` manages Wine-XIV (`10.8`/`8.5`) and `dxvk-gplasync` (`2.6.1-1`/`2.7-1`) with embedded SHA-512 checksums. No active UMU backend.
- **Emulate:** Separate compatibility abstraction, SHA-512 verification, `KEYRING → NONE` credential fallback (`KeychainSecretProvider.cs`), gamepad first-time setup UX, independent optional mod layer.
- **Avoid initially:** Custom Wine fork maintenance, 3 overlapping Wine release channels, Steamworks dependency for basic launch, custom `patched-Wine` PID mapping (like `UnixDalamudRunner`).

### 4.4 Flatpak + UMU & Steam Shortcut Discovery

**[CONFIRMED FROM SOURCE]**
- `pressure-vessel` natively supports Flatpak 1.12+ via `wrap-flatpak.c` using `org.freedesktop.portal.Flatpak` (not unrestricted `org.freedesktop.Flatpak` host spawn!).
- **Best Flathub reference:** **Bottles** (`com.usebottles.bottles` commit `7d04e03c...`) directly bundles pinned `umu-launcher` `1.4.4` zipapp + license inside `/app/bin/umu-run`. **Heroic** (`2.22.4`) uses Freedesktop 26.08 + `--allow=multiarch --allow=devel --allow=per-app-dev-shm --device=all --filesystem=xdg-data/umu:create` + i386/GL32 extensions.
- **Known Flatpak pitfall:** Missing 32-bit extensions cause `libdl.so.2` startup failure ([`umu-launcher #431`](https://github.com/Open-Wine-Components/umu-launcher/issues/431)).
- **Steam shortcuts:** Binary KeyValues `shortcuts.vdf` under `<SteamRoot>/userdata/<id>/config/shortcuts.vdf` (check both native `~/.local/share/Steam` / `~/.steam/steam` and Flatpak `~/.var/app/com.valvesoftware.Steam/...`). AppID = `CRC32(quoted_exe + app_name) | 0x80000000`. Must ensure Steam is exited before editing to avoid overwrite; keep backup + atomic replace.
