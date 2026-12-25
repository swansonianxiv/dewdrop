# Upstream Ecosystem, Licensing Ledger & Contribution Strategy — DQXPenguin

**Document status:** Planning baseline (December 19, 2026)  
**Disclaimer:** This ledger summarizes engineering licensing observations, **not legal advice**. Obtain qualified legal review before redistributing third-party assets or enabling project monetization/donations.

---

## 1. Upstream Dependency & Reference Ledger

| Project / Artifact | Latest Snapshot Checked | License | Redistribution / Usage Policy for DQXPenguin |
|---|---|---|---|
| **Dragon Quest X Online** (Square Enix) | V8.1.2 (2026-11-25) · Trial `DQXInstaller_ft.zip` (2025-08-21) | Proprietary (Square Enix Software License & User Agreement) | **NEVER mirror or bundle.** Download trial directly from `download.dqx.jp` at user request; user supplies paid expansion installers. |
| [`dqxclarity`](https://github.com/dqx-translation-project/dqxclarity) | `v6.9.0` (`618c48bd...`, 2026-12-15) | **DBAD Public License v1.2** (Dec 2023; GitHub `NOASSERTION`) — non-OSI, forbids copying+renaming & redistribution for profit incl. donations | **DO NOT fork, copy code, or bundle.** Download official release ZIP at user's explicit action into isolated directory. |
| `dqx_translations`, `dqx-custom-translations`, `dqx_en_config`, `dqx_en_launcher`, `ETPLocalizer`, `dqx-send-to-chat`, + 11 sibling repos | Audited 2026-12-19 | **No root license** (`license: null`). Narrow exceptions: `custom_checks/*/setup.py` (`GPLv3+`), `lib/JSON.ahk` (`WTFPL`), `dqxcrypt` (`MIT`). `dqx_en_config`/`launcher` carry Square Enix © + `ResourceHacker.exe`. | **DO NOT mirror, bundle, or copy datasets/patched EXEs.** |
| **DragonHook** (`DqxClarity/native/version.dll`) | SHA-256 `3d8e1eff...` | **Unknown** (closed-source prebuilt x86 binary; author/license unverified) | **DO NOT redistribute separately.** Managed solely through user-installed `dqxclarity`. |
| `english.clpk` (`textfix.dll`, `textscroll.dll`, ETP/RPS/JSON) | 2026-12-19 asset (SHA-256 `f8e7df88...`) | Mixed / unspecified (contains executable x86 DLLs) | **DO NOT mirror or bundle.** Treat as executable software. |
| [`umu-launcher`](https://github.com/Open-Wine-Components/umu-launcher) | `1.4.4` (`cf3d1b10...`, 2026-07-25) | **GPL-3.0** | Safe to depend on (system) or bundle zipapp + license text in Flatpak (requires GPL-compatible license, e.g., GPL-3.0-or-later, & source offer compliance). |
| [`umu-protonfixes`](https://github.com/Open-Wine-Components/umu-protonfixes) | `d16426b3...` | **BSD-2-Clause** | Permissive; target for future DQX entry PR. |
| [`umu-database`](https://github.com/Open-Wine-Components/umu-database) | `8a5c4231...` | **GPL-3.0** | Target for registering official DQX Online entry (**currently 0 entries**). |
| [`GE-Proton`](https://github.com/GloriousEggroll/proton-ge-custom) | `GE-Proton11-19` (`ba902cca...`, 2026-12-14) | BSD-3-Clause wrapper + mixed component licenses | Download at runtime from official GitHub Releases with SHA-512 check; do not mirror casually. |
| [`Proton-CachyOS`](https://github.com/CachyOS/proton-cachyos) | `cachyos-11.0-20261204-slr` (`e4b9e4a2...`, 2026-12-16) | BSD-3-Clause wrapper + mixed component licenses | Download at runtime from official GitHub Releases with SHA-512 check. |
| [`Valve Proton`](https://github.com/ValveSoftware/Proton) | `proton-11.0-3` (`e78e1232...`, 2026-11-24) | BSD-3-Clause wrapper + mixed | Reference & bug-report upstream. |
| [`Steam Runtime Tools`](https://gitlab.steamos.cloud/steamrt/steam-runtime-tools) | `3d111813...` (`steamrt4` / `4183110`) | LGPL-2.1-or-later + mixed | Downloaded & SHA-256-verified by UMU from `repo.steampowered.com`. |
| [`Wine` / `Wine-Staging`](https://github.com/wine-mirror/wine) | `11.11` (`f6c044e1...` / `4d000a90...`) | LGPL-2.1-or-later + exceptions | Invoke host/user-installed Wine in `SystemWineBackend`. |
| [`Winetricks`](https://github.com/Winetricks/winetricks) | `f3890f67...` | LGPL-2.1-or-later | **Note:** License covers script only — **NOT** retrieved Microsoft CABs (`wmp11`)! Omit `wmp11` by default. |
| [`XIVLauncher.Core`](https://github.com/goatcorp/XIVLauncher.Core) | `1.4.0` (`06c32980...`, 2026-04-08) | GPL-3.0 | Architectural reference only (no code copied). |
| [`XLM`](https://github.com/Blooym/xlm) | `v0.4.0` (`242ce078...`) | **AGPL-3.0** | Reference only — **do not copy code** into DQXPenguin unless choosing AGPL. |
| [`Bottles`](https://github.com/flathub/com.usebottles.bottles) / [`Heroic`](https://github.com/flathub/com.heroicgameslauncher.hgl) / [`Lutris`](https://github.com/flathub/net.lutris.Lutris) | Flathub manifests (Dec 2026) | GPL-3.0 | Reference for Flatpak UMU bundling & `shortcuts.vdf` (note Lutris vendors MIT-licensed `ValvePython VDF 3.2`). |
| [`AberrantWolf/dqx-proton-helper`](https://github.com/AberrantWolf/dqx-proton-helper) | `6ace0e35...` (2026-11-07) | Unlicense | Primary Wine 11.11 research reference. |
| [`ethene.wiki`](https://ethene.wiki/wiki/Linux_Installation?oldid=22248) | rev `22248` (2026-11-26) | CC BY-SA 4.0 | Community doc reference & contribution target. |
| [`fontworks-fonts/DotGothic16`](https://github.com/fontworks-fonts/DotGothic16) | `14517183...` (2021-10-22) · TTF SHA-256 `155da8f318553c11d9dffc2affbc7c2114c6a46f9740bcf639ed5568af92be71` · OFL SHA-256 `b6630c61ea078cacd7fabe37d14ffe557a0b45b06683374a9aa9e24262993e33` | **SIL OFL-1.1** (no Reserved Font Name) | Embedded unmodified via `include_bytes!` alongside `DotGothic16-OFL.txt` (FSF/OFL FAQ compatible aggregation with `GPL-3.0-or-later`; never sold standalone). |

---

## 2. Clean-Room Distribution Rules

| Category | DQXPenguin MAY Distribute | DQXPenguin MUST Fetch from Official Upstream | DQXPenguin MUST NEVER Bundle / Mirror / Bypass |
|---|---|---|---|
| Own Rust/CLI/GUI code + docs + icons | Yes (under `GPL-3.0-or-later`) | — | — |
| `DotGothic16-Regular.ttf` + `DotGothic16-OFL.txt` | Yes, unmodified with `SIL OFL-1.1` license text (never sold standalone) | — | Modified copies under the same name or standalone resale |
| `umu-launcher` zipapp (in Flatpak) | Yes, with full GPLv3 license + source compliance | Preferred on non-Flatpak | — |
| `GE-Proton` / `Proton-CachyOS` / `steamrt4` | No (avoid redistributing mixed-license tarballs) | Yes (pinned + SHA-512/SHA-256 verified) | — |
| `DQXInstaller_ft.zip` | No | Yes, directly from `download.dqx.jp` on user action | Paid expansion installers, patched client files, `DQXConfig`/`DQXLauncher` modified EXEs |
| `dqxclarity.zip` & `english.clpk` | No | Yes, directly from `dqx-translation-project` releases on user action | Mirrored/modified copies, DragonHook `version.dll` standalone |
| Microsoft `wmp11` / Windows DLLs | No | Avoid entirely (Wine 11 / Proton 11 handle WMV3 natively) | Redistributed Windows CABs/DLLs |
| Auth / Region / Anti-cheat | — | Delegate to official `DQXBoot.exe` | Credential scraping, OTP bypass, region-lock circumvention |

---

## 3. Targeted Upstream Contributions (Approach D Playbook)

Execute opportunistically after Milestone 0 produces reproducible evidence (respecting each maintainer's stated scope):

1. **`Open-Wine-Components/umu-database` + `umu-protonfixes`** *(High value, low friction):*
   - Register an official **Dragon Quest X Online** entry (currently 0 entries in `umu-database`!).
   - Once M0 proves a minimal runtime fix set, submit a tiny verified protonfix (e.g., `PROTON_USE_WOW64=1`, `ja_JP.UTF-8` check) so **all** Linux launchers (Heroic, Lutris, Bottles, DQXPenguin) benefit.
2. **`Open-Wine-Components/umu-launcher`** *(Targeted bug report / test data):*
   - Add our benign 2-process container re-entry reproduction notes to [`#746`](https://github.com/Open-Wine-Components/umu-launcher/issues/746) if confirmed.
3. **`dqx-translation-project/dqxclarity`** *(Respect non-Linux support policy — keep PRs strictly small, cross-platform beneficial, and opt-in):*
   - Opt-in diagnostic report exposing resolved `Game/version.dll` path, loaded modules, and pipe readiness (helps Windows users too!).
   - Uniform SHA-256 check on `DownloadCatalogPackAsync` and `ImportZipFromDisk` (matching `ApplyUpdateAsync`) + optional authenticated manifest support.
   - Non-destructive `Game/mods` handling (don't wipe unrelated user mods) and ownership check before `RefreshSupportDllIfStale` overwrites `Game/version.dll`.
   - Separate secret storage (API keys / credentials) from non-secret `user_settings.ini`.
4. **`ValveSoftware/Proton` / `GloriousEggroll/proton-ge-custom` / `WineHQ`:**
   - File clean, minimized regression reports with logs for any WMV3/WMAv2, WoW64, or X11 `first-map` defects reproduced in M0.
5. **`ethene.wiki`:**
   - Update Linux Installation guide with M0-verified findings (e.g., remove unverified `WINE_DISABLE_FAST_ALLOC=1`, clarify `steamrt4` / `WINEARCH=wow64` / `Wine 11.11` / `SimultaneousLaunch` without plaintext credentials).
