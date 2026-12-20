# Architecture & Technology Stack — DQXPenguin

**Document status:** Planning baseline (December 19, 2026)  
**Architectural principle:** Favor the **least complicated architecture** capable of delivering a reliable, XIVLauncher-like Linux experience while staying legally clean-room and maintainable by a solo developer assisted by coding agents.

---

## 1. Phase 2 — Evaluation of Four Architectural Approaches

| Criterion | Approach A: Native Linux Wrapper | Approach B1: Thin Hybrid *(Recommended Evolution)* | Approach B2: Deep Hybrid (Linux UI + Win32 Agent) | Approach C: Native DQXClarity Port | Approach D: Upstream Contributions Only / Pair |
|---|---|---|---|---|---|
| **Description** | Native launcher manages prefix, runtime, DQX install, and runs unmodified Windows `dqxclarity.exe` inside the same prefix/container. | Extends A with native Linux orchestration of Clarity installation, updates, non-secret config, pack inspection, Ollama health, and pre-flight checks. | Rebuilds Clarity UI/providers/SQLite natively on Linux; keeps a custom Windows hook/pipe relay inside Wine over localhost TCP/socket. | Ports entire `dqxclarity` to Linux (replacing Win32 hooks/pipes/DragonHook/LocaleHook). | No standalone launcher; submit Linux/Wine PRs to `dqxclarity`, `umu-database`, `Proton`, and `ethene.wiki`. |
| **Technical Feasibility** | **Highest** | **High** | Moderate (high cross-boundary complexity) | **Low** (no Win32 pipe↔UDS bridge; closed-source x86 `version.dll`) | Low alone (maintainers explicitly decline Wine support) |
| **Engineering Complexity** | Low–Medium | Medium | High | Very High | Low (code), High (social/upstream acceptance) |
| **Pros** | Zero Clarity fork; survives weekly Clarity updates; preserves both DragonHook & PacketWarden intact; avoids `UMU_CONTAINER_NSENTER`. | Same durability as A, plus polished XIVLauncher-like UX, Ollama monitoring, digest checks, rollback, and redacted diagnostics. | Native Linux UI/keyring for API keys; Linux-native LLM/DB stack. | Pure native experience *(in theory)*. | Minimal maintenance burden; benefits entire ecosystem. |
| **Cons** | Users still see Clarity's Windows/Avalonia window once (unless `/r` auto-minimized). | Small surface coupling to Clarity's directory layout & optional `/r` flag (never touching `user_settings.ini` secrets). | Must maintain custom Windows bridge + Wine IPC protocol + break on upstream Clarity packet/UI changes. | Legally & technically blocked by DBAD v1.2, closed-source DragonHook, `CreateRemoteThread` injection, Win32 pipes. | Leaves ordinary users stuck with `curl | bash`, Protontricks, and Steam non-Steam hackery. |
| **Dev Time (Solo + Agents)** | 6–9 weeks (MVP) | **7–10 weeks (MVP), 12–17 weeks (v1.0)** | 20–30+ weeks | 35–50+ weeks (plus reverse-engineering) | 2–4 weeks (doesn't deliver launcher UX) |
| **Maintenance Burden** | Low–Medium | **Low–Medium** | High | Extreme | Very Low |
| **Compatibility Risks** | Wine/Proton rendering of Avalonia SW Skia + Gamescope multi-window. | Same as A, mitigated by `/r` + `SimultaneousLaunch`. | Custom IPC latency/timeout bugs + double Wine↔Linux sync failures. | Constant breakage on every DQX patch & `english.clpk` plugin update. | Cannot control upstream merge timelines. |
| **Upstream Dependency Risk** | Low–Medium (depends on release ZIP layout & `/r`). | Low–Medium (versioned adapter isolated in `ClarityManager`). | High (must track internal C# classes & native hooks). | Extreme. | High (maintainer stated non-goal). |
| **Licensing Considerations** | **Clean-room:** downloads official upstream releases directly; zero copying of DBAD/unlicensed code. | **Clean-room:** zero bundling of DBAD/Square Enix/DragonHook binaries. | Requires rights review to reuse Clarity source (DBAD v1.2 forbids profit/donations on redistributed code). | **Blocked** unless fully clean-room rewritten and DragonHook replaced. | PRs follow each repo's license (DBAD v1.2 / GPLv3 / BSD). |
| **Recommended Use Case** | Milestone 0–1 foundation. | **Primary target architecture for DQXPenguin.** | Revisit *only* if Avalonia SW Skia fails catastrophically in M0. | **Reject.** | **Execute alongside B1** (`umu-database` + small Clarity opt-in PRs). |

### Ranked Recommendation

1. **Rank 1 — Approach A → Progressive B1 + Targeted Approach D** (build a clean-room native Linux wrapper/thin hybrid, complemented by minimal upstream PRs to `umu-database`/`umu-protonfixes`, `ethene.wiki`, and opt-in `dqxclarity` diagnostics).
2. **Rank 2 — Pure Approach A** (viable fallback if GUI configuration of Clarity proves brittle).
3. **Rank 3 — Deep Approach B2** (contingency only if running `dqxclarity.exe` under Wine/Proton completely fails in M0).
4. **Rank 4 — Approach C** (rejected on both technical and licensing grounds).

---

## 2. Phase 3 — Technology Stack Evaluation

Evaluated across all 10 required criteria (scale: 1–5 or concise rating). **Crucial note:** C#/Avalonia does **not** gain meaningful code-sharing with `dqxclarity` because DQXPenguin should remain legally clean-room (DBAD v1.2 forbids donation-funded redistribution and 17 sibling repos lack licenses) and does not link `DqxClarity.csproj`.

| Criterion | Rust + `iced` *(Recommended)* | Rust + Tauri v2 (WebKitGTK) | Rust + GTK4/Relm4 (or `egui`) | C# / .NET 10 + Avalonia | Qt6 (C++ / PySide6) | Kotlin + Compose Multiplatform |
|---|---|---|---|---|---|---|
| **Linux Desktop Integration** | Good (Wayland/X11, XDG, portals) | Good (system tray, webview) | **Excellent** (GTK4) / Basic (`egui`) | Good (Avalonia X11/Wayland) | **Excellent** (KDE/Qt) | Fair (JVM desktop quirks) |
| **Startup Speed** | **<200 ms** | 300–800 ms (WebKit init) | **<200 ms** | 300–700 ms | 200–500 ms | 800 ms–2 s (JVM warm-up) |
| **Memory Consumption** | **~30–60 MB RSS** | 120–250+ MB (WebKit processes) | **~25–60 MB** | 80–160 MB | 50–100 MB (C++) / 90–150 MB (Py) | 180–350 MB |
| **Binary Size** | **~15–25 MB** | ~10–20 MB (+ host WebKitGTK) | ~15–25 MB | ~50–100 MB (self-contained) | ~40–100+ MB bundled | ~80–150+ MB bundled JRE |
| **GUI Flexibility & Polish** | Good–Very Good (custom themes, distinctive look) | **Excellent** (HTML/CSS/modern animations) | Good (HIG-native) / Utility (`egui`) | Very Good (XAML) | **Excellent** (QML) | Good (Material-leaning) |
| **Maintainability** | **High** (strong types, single language) | Medium–High (Rust + TS/JS + IPC glue) | High (`GTK4` verbose lifecycles) | High (modern C#) | Medium (CMake/Qt/Py bindings) | Medium |
| **Async Process Management** | **Excellent** (`tokio`, `nix`, `flock`, pipes) | **Excellent** (same Rust core) | **Excellent** (same Rust core) | Good (`System.Diagnostics.Process`) | Fair–Good | Fair |
| **Clarity Code Compatibility** | None needed (external process) | None needed | None needed | **Minimal practical gain** (DBAD v1.2!) | None | None |
| **Packaging (AppImage/Flatpak/SteamOS)** | **Excellent** (tiny static/glibc binary, zero WebKit bugs) | Medium (WebKitGTK/NVIDIA/Gamescope DMABUF quirks!) | Good (GNOME SDK) | Good (Freedesktop + .NET SDK) | Medium (large Qt runtime) | Poor–Medium (JRE + Skia) |
| **Solo Dev + Agent Suitability** | **High** (Rust already installed on host; compiler catches bugs) | High (agents excel at TS+Rust) | Medium | High (needs .NET SDK installed) | Medium | Low–Medium |

### Selected Stack & Justification

- **Core & CLI (`dqxpenguin-core`, `dqxpenguin-cli`):** **Rust** (stable, edition 2024). Already installed on the dev host (`rustc`/`cargo`). Ideal for safe archive extraction, SHA-256/SHA-512 verification, `flock` prefix locking, async subprocess supervision (`tokio`), binary VDF parsing, and Secret Service (`oo7` / `zbus`).
- **GUI (`dqxpenguin-gui`):** **Rust + `iced`** (**confirmed by user**).
  - Single-language Cargo workspace — zero JS/Node bundler, zero WebKitGTK runtime.
  - Built-in `tiny-skia` software rendering fallback alongside `wgpu`, avoiding the exact WebKitGTK DMABUF / NVIDIA / Gamescope blank-window failures that plague Tauri/Electron apps on Steam Deck and Wayland.
  - Explicit Elm/MVU architecture maps cleanly onto launcher state machines and controller focus navigation (`gilrs`).
  - **Low-regret alternative:** Because all business logic lives in `dqxpenguin-core`, **Tauri v2** remains a drop-in GUI swap *if* the user decides HTML/CSS iteration speed outweighs WebKitGTK/Gamescope risk.
- **Project License:** **`GPL-3.0-or-later`** (**confirmed by user**; matches `XIVLauncher.Core`, `Heroic`, `Lutris`, and `Bottles`, and ensures frictionless compliance when bundling GPLv3 `umu-launcher` zipapp in Flatpak).
- **Translation Provider Breadth:** User requested supporting **many translation options** — when translation integration begins (M1/M3), model all 10 `dqxclarity` backends (`deepl`, `google`, `googlefree`, `googletranslatepa`, `chatgpt`, `openaicompat`, `libretranslate`, `yandex`, `ollama`, `echo`/`none`) cleanly in config/wizard UX.

---

## 3. System Architecture & Component Design

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                    DQXPenguin User Interfaces                           │
│   dqxpenguin-gui (Rust + iced, 1280×800 Deck-ready)   dqxpenguin-cli   │
└────────────────────────────────┬────────────────────────────────────────┘
                                 │  (typed commands + event stream)
┌────────────────────────────────▼────────────────────────────────────────┐
│                       dqxpenguin-core (Rust)                            │
│  ┌──────────────────┐ ┌──────────────────┐ ┌─────────────────────────┐  │
│  │ RuntimeCatalog   │ │ RuntimeInstaller │ │ CompatibilityBackend    │  │
│  │ pinned tags+hash │ │ SHA-512/safe tar │ │  ├─ UmuProtonBackend    │  │
│  └──────────────────┘ └──────────────────┘ │  └─ SystemWineBackend   │  │
│  ┌──────────────────┐ ┌──────────────────┐ └─────────────────────────┘  │
│  │ PrefixManager    │ │ InstallCoord.    │ ┌─────────────────────────┐  │
│  │ flock/init/snap  │ │ Trial + Exp.     │ │ GameSessionSupervisor   │  │
│  └──────────────────┘ └──────────────────┘ │ state machine + watch   │  │
│  ┌──────────────────┐ ┌──────────────────┐ └─────────────────────────┘  │
│  │ ClarityManager   │ │ OllamaMonitor    │ ┌─────────────────────────┐  │
│  │ isolated dir+/r  │ │ 127.0.0.1:11434  │ │ SteamShortcutManager    │  │
│  └──────────────────┘ └──────────────────┘ │ atomic binary VDF       │  │
│  ┌──────────────────┐ ┌──────────────────┐ └─────────────────────────┘  │
│  │ SecretStore(oo7) │ │ Diagnostics      │                              │
│  │ KEYRING→NONE     │ │ allowlist export │                              │
│  └──────────────────┘ └──────────────────┘                              │
└────────────────────────────────┬────────────────────────────────────────┘
                                 │  (env + argv; NO shell interpolation)
        ┌────────────────────────┴────────────────────────┐
        ▼                                                 ▼
  umu-run (1.4.4) + steamrt4                    Host Wine 11.x (wow64)
  + pinned Proton (GE / CachyOS)                + host GStreamer + Gecko
        └────────────────────────┬────────────────────────┘
                                 ▼
              Dedicated Persistent Prefix (64-bit WoW64)
    ┌──────────────────────────────────────────────────────────┐
    │  drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X/  │
    │   ├─ Boot/DQXBoot.exe → DQXLauncher.exe → DQXTitle.exe   │
    │   └─ Game/DQXGame.exe + version.dll (DragonHook) + mods/ │
    │  drive_c/dqxpenguin-tools/dqxclarity/ (ISOLATED dir!)    │
    │   └─ dqxclarity.exe [/r] (SimultaneousLaunch)            │
    │        ├─ PacketWarden.dll ↔ \\.\pipe\dqxclarity{,_web}  │
    │        └─ HTTP POST → Linux Ollama (127.0.0.1:11434)     │
    └──────────────────────────────────────────────────────────┘
```

### Key Architectural Invariants

1. **Zero shell interpolation:** Always invoke `umu-run`, `wine`, and installers using explicit `std::process::Command` / `tokio::process::Command` `argv` vectors and curated `env` maps.
2. **Per-prefix exclusive lock (`flock`):** All mutating operations (prefix init, installer runs, font/Gecko setup, runtime switch, backup/restore, Clarity update) acquire an exclusive lockfile inside `<prefix>/.dqxpenguin.lock`.
3. **Single-container English launch:** Run `dqxclarity.exe` inside the primary `umu-run` (or `wine`) invocation with `WINEDLLOVERRIDES="version=n,b"` and Clarity's `SimultaneousLaunch` enabled. This shares the exact wineserver, user SID, registry, and Win32 named pipes without needing `UMU_CONTAINER_NSENTER=1`.
4. **Strict directory isolation:** `dqxclarity/` lives in its own directory (never inside DQXPenguin's binary/data folders) because Clarity's `UpdateService` removes non-preserved files in its directory. Game data, prefix state, runtimes, and launcher config are decoupled so repairing a runtime never deletes the 48+ GB game install.
5. **Process lifecycle state machine:**
   ```text
   Idle → Preparing → Installing / Updating → Ready → Launching → Running → Stopping → Ready
   ```
   Because `DQXBoot.exe` spawns `DQXLauncher.exe` → `DQXTitle.exe` → `DQXGame.exe` and may exit during self-update, `GameSessionSupervisor` monitors descendant/prefix process presence rather than only the initial PID.
6. **Zero plaintext credential ingestion:** DQXPenguin never reads, writes, logs, copies, or exports Clarity's `user_settings.ini` secrets or `%APPDATA%/dqxclarity/cache/` cookies. Any future DQXPenguin-owned secret uses Freedesktop Secret Service (`oo7`) with `KEYRING → Session-Only → NONE` fallback (mirroring `XIVLauncher.Core`).
7. **Multi-GPU awareness:** On dual-GPU hosts (such as AMD RX 9070 XT dGPU + Radeon 610M iGPU), support explicit `DXVK_FILTER_DEVICE_NAME` / `DRI_PRIME` selection so games never accidentally bind to the iGPU.

### Patterns Adopted from UnverumLinux (`/home/smilebomb/Documents/Projects/UnverumLinux`)

- **AppImage env scrubbing (`host_env.rs`):** Scrub `APPIMAGE_POLLUTED_ENVS` and restore `APPIMAGE_ORIG_LD_LIBRARY_PATH` when invoking `umu-run`, `wine`, or `xdg-open`.
- **Testable launch DI (`launcher.rs`):** `SpawnSpec` + `ProcessRunner` trait (`OsProcessRunner` / `FakeRunner`) and early-exit stderr capture (`last_launch.log`), strictly avoiding `sh -c` shell interpolation.
- **Hardened staging extractor (`mods/archives.rs`):** Sibling temp staging + `WalkDir::follow_links(false)` symlink rejection + canonical root containment, upgraded with **SHA-256/SHA-512 verification**, strict `enclosed_name()` rejection, and **zip-bomb limits**.
- **Atomic state persistence (`storage.rs`):** `.tmp → .bak → rename` upgraded with `sync_all()` fsync + surfaced error recovery (no silent `unwrap_or_default()`), plus `tokio::sync::Mutex` and `flock` locking.
- **Pure-Rust TLS & Release CI:** `reqwest` with `rustls-tls` (`default-features = false`), `ubuntu-22.04` build floor, `SHA256SUMS.txt`, and tag-vs-manifest checks.

---

## 4. XDG Storage Layout (SteamOS-Safe, Zero Root Required)

```text
~/.config/dqxpenguin/
  └─ config.toml                  # UI prefs, active profile, non-secret settings
~/.local/share/dqxpenguin/
  ├─ runtimes/
  │   ├─ umu/1.4.4/               # optional managed zipapp (if not system/Flatpak)
  │   ├─ ge-proton/<tag>/         # SHA-512 verified, pinned releases
  │   └─ proton-cachyos/<tag>/
  ├─ prefixes/<profile>/          # dedicated 64-bit WoW64 prefix (+ .dqxpenguin.lock)
  │   └─ drive_c/
  │       ├─ Program Files (x86)/SquareEnix/DRAGON QUEST X/
  │       └─ dqxpenguin-tools/dqxclarity/   # isolated from DQXPenguin!
  ├─ backups/<profile>/           # prefix metadata/registry snapshots before upgrades
  └─ manifests/runtime-catalog.json
~/.cache/dqxpenguin/
  └─ downloads/                   # transient staging, cleaned after atomic publish
~/.local/state/dqxpenguin/
  └─ logs/                        # rotated, redacted session logs
```

---

## 5. Packaging & Distribution Architecture

Rollout order (deferring hardest sandbox work until core compatibility is proven):
1. **GitHub Releases tarball (M2 Alpha):** Simple user-space install (`~/.local/bin/dqxpenguin`), transparent contents.
2. **AppImage (M2–M3):** Single-file desktop distribution (`~/Applications/DQXPenguin.AppImage`); note `umu-run` zipapp requires host Python 3.10+ (check/warn clearly).
3. **Flatpak / Flathub (M3–M4, primary SteamOS/consumer format):** Follow **Bottles** (`com.usebottles.bottles`) pattern — bundle pinned `umu-launcher 1.4.4` zipapp + GPLv3 license at `/app/bin/umu-run`; use `pressure-vessel`'s native `org.freedesktop.portal.Flatpak` path (`wrap-flatpak.c`, Flatpak 1.12+). Start with narrow permissions (`--share=network`, `--share=ipc`, `--socket=x11`, `--socket=wayland`, `--socket=pulseaudio`, `--device=dri`, `--allow=multiarch`, `--allow=per-app-dev-shm`, `--filesystem=xdg-data/umu:create`, i386/GL32 extensions), widening only when a reproducible test demands it (e.g., controllers, external SD card, Steam `shortcuts.vdf`). **Avoid** unrestricted `--talk-name=org.freedesktop.Flatpak` host escapes.
4. **AUR / `.deb` / `.rpm` (M4+):** Community-maintained AUR recipe first; native distro packages after v1.0 stabilization.

---

## 6. UX & Visual Design Principles (Post-PoC)

- **Do not invest in visual polish until M0 proves gameplay + translation.**
- Progressive disclosure: first-run wizard asks only **Install directory**, **Free Trial vs. Existing/Paid**, and **English Translation (On/Off)**. Wine, Proton, Winetricks, env vars, and DLL overrides live inside an optional *Advanced* drawer.
- Plain-English status and error messages (e.g., *"Cutscene decoder missing on your system"* instead of raw `gst-inspect` dumps; *"The game updater restarted itself — continuing automatically"* instead of *"Exit code 0"*).
- Designed for **1280×800** and desktop resolutions with unmistakable keyboard/gamepad focus states (Steam Deck Gaming Mode ready).
- Distinctive, warm, adventure-inspired visual identity — avoid generic dark-purple SaaS dashboard clutter.
