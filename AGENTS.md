# AGENTS.md — Dewdrop Engineering & Orchestration Constitution

Read this file and the relevant docs in [`docs/`](docs/) before making any plan or edit in this repository.

---

## 1. Project Mission

**Dewdrop** *(formerly DQXPenguin)* is an open-source native Linux compatibility launcher enabling English-speaking Linux and Steam Deck users to install, configure, update, and play *Dragon Quest X Online* (with optional `dqxclarity` English translation) as smoothly as XIVLauncher — without requiring users to touch Wine, Proton, Winetricks, Protontricks, env vars, or a terminal.

**Current phase:** **M0a + M1 (`c8d725f`), M0b live Clarity translation (`T-003` — English menus, NPC nameplates, and live dialogue `[EXPERIMENTALLY VERIFIED]` on CachyOS RX 9070 XT), and Milestone 2 (`T-010` `9a8dbbc`, `T-011` `d09fa93`, `T-012` `986b44c`, `T-013` `11b5a22`/`eb1f70e`/`aa551d4`, `PrefixLock` fix `73033de`, UI/UX overhaul `642a58f`, `Game/mods` detection `f922b1f`) complete. Level 2 near-one-click DQXClarity setup in progress; Ubuntu VM, real Steam Deck, and `<250 ms` startup timing remain `[UNTESTED]`.**

---

## 2. Non-Negotiable Engineering, Security & Legal Rules

1. **Evidence over assumption.** Never claim anything works or has been tested unless it was actually executed and verified. Every technical report, PR description, and doc edit MUST tag claims clearly:
   - `[CONFIRMED FROM SOURCE]` — verified from pinned Git commits, source files, manifests, or static archive/PE inspection.
   - `[CONFIRMED FROM DOCS]` — verified from official vendor/upstream documentation.
   - `[COMMUNITY-REPORTED]` — published third-party report (not yet reproduced by us).
   - `[HYPOTHESIS]` — engineering inference requiring validation.
   - `[UNTESTED]` — not yet executed/verified.
   - `[EXPERIMENTALLY VERIFIED]` — executed and reproduced directly by Dewdrop with recorded command, runtime version, and result.
2. **Never treat the launcher or title screen as gameplay compatibility.** Gameplay proof requires entering a playable 3D zone, movement, and (for translation) verified English menus + story + live NPC translation.
3. **Never bypass access controls, DRM, authentication, anti-cheat, or geographic restrictions.** Delegate Square Enix authentication to the official `DQXBoot.exe` / `DQXLauncher.exe` by default.
4. **Strict clean-room licensing.**
   - **Never** bundle, mirror, vendor, or copy Square Enix game files/installers, modified EXEs (`dqx_en_config`/`dqx_en_launcher`), `dqxclarity` code/ZIPs (**DBAD Public License v1.2** forbids redistribution for profit incl. donations), `dqx-translation-project` sibling datasets (no root license), closed-source DragonHook `version.dll`, `english.clpk` plugins, or Microsoft CABs (`wmp11`).
   - Treat `.clpk` packs as **executable software** (`textfix.dll`, `textscroll.dll`).
   - License for Dewdrop itself: `GPL-3.0-or-later` (**confirmed by user**).
5. **Zero plaintext credentials or secret leakage.**
   - Never read, modify, copy, display, sync, or export any existing `dqxclarity` `user_settings.ini` secrets or `%APPDATA%/dqxclarity/cache/` cookies.
   - **Approved Level 2 exception (create-only non-secret bootstrap):** When `user_settings.ini` does not yet exist, Dewdrop may create it atomically (`O_CREAT | O_EXCL | O_NOFOLLOW`, `0600`) with non-secret defaults only (`installdirectory`, `simultaneouslaunch`, `activelanguagepacks`, `automaticlanguagepackupdates`, `seenwelcomemessage`, `languagepackfirstrundone`, `translate_service`, and non-secret `ollama_url`). If the file already exists, never open, read, or alter it; never write passwords, API keys, or `[players]` entries.
   - Store any Dewdrop-owned secrets only via Freedesktop Secret Service (`oo7`) with `KEYRING → Session-Only → NONE` fallback.
   - Diagnostic exports MUST be **allowlist-generated** with preview before saving.
6. **Zero shell interpolation.** Invoke `umu-run`, `wine`, and installers using explicit `argv` vectors and curated `env` maps.
7. **Strict directory isolation.** Keep `dqxclarity` inside its own isolated directory (`drive_c/dewdrop-tools/dqxclarity/`, with symlink-safe fallback to legacy `drive_c/dqxpenguin-tools/dqxclarity/`) because its `UpdateService` deletes non-preserved files in its directory. Keep game files, prefixes, runtimes, and launcher data decoupled.
8. **Easy Play protection.** Warn prominently before any destructive prefix reset or uninstall — unregistered Easy Play characters are permanently lost if deleted.
9. **No premature abstraction or visual polish before M0 passes.** Do not build GUI code until Milestone 0 proves base gameplay + DQXClarity static & live translation end-to-end.

---

## 3. Architecture Summary

- **Approach:** Native Linux wrapper evolving into a **thin hybrid** (Approach A → B1) + targeted upstream PRs (Approach D). **Do NOT** port `dqxclarity` natively to Linux or fork it.
- **Stack:** Rust Cargo workspace (`edition = "2024"`), **confirmed by user** (`Rust + iced`):
  - `crates/dewdrop-core` — headless engine (`RuntimeCatalog`, `RuntimeInstaller`, `CompatibilityBackend` [`UmuProtonBackend` + `SystemWineBackend`], `PrefixManager`, `InstallCoordinator`, `ClarityManager`, `OllamaMonitor`, `GameSessionSupervisor`, `SteamShortcutManager`, `SecretStore`, `Diagnostics`).
  - `crates/dewdrop-cli` — scriptable CLI & M1 integration harness.
  - `crates/dewdrop-gui` — `iced` native Linux GUI (1280×800 Steam Deck-ready; `tiny-skia` software fallback). Support **broad multi-provider translation options** (all `dqxclarity` backends) when translation integration begins.
- **Confirmed test environment:** CachyOS `x86_64`, AMD Radeon RX 9070 XT (dGPU) + Radeon 610M (iGPU), 911 GB free, `gamescope 3.17.1`, US connection, trial account. No local Steam Deck (user owns an **AYN Thor**, which is Android 13 / ARM64 and out of scope for the native x86_64 Linux launcher).
- **Single-container English launch:** Launch `dqxclarity.exe` (with `WINEDLLOVERRIDES="version=n,b"` and `SimultaneousLaunch`) inside the **same** prefix and active container/wineserver so `PacketWarden.dll` named pipes work without relying on `UMU_CONTAINER_NSENTER=1` (open bug `umu-launcher #746`).

---

## 4. Agent Orchestration & Delegation Protocol

- **Orchestrator responsibilities:** Technical direction, architectural consistency, research synthesis, task decomposition, reviewing child outputs, resolving contradictions, validating results, and blocking scope creep.
- **Coding Agent delegation:** Use **Gemini Helium** for research, audits, and planning prep until Rust coding starts. Once M1 coding begins, delegate complex coding, source audits, compatibility debugging, and implementation tasks to **GPT-6.3 Astra** (`providerInstanceId: "codex"`, `model: "gpt-6.3-astra"`) via `delegate_task` when available. **If `gpt-6.3-astra` is unavailable, report that limitation explicitly to the user before substituting another model.**
- **Parallelism & file ownership:**
  - Every task gets an explicit list of owned files (see [`docs/TASKS.md`](docs/TASKS.md)).
  - **Never** let two parallel agents edit the same file. Use `isolation: "worktree"` for concurrent code edits.
- **Mandatory child report format:** Every delegated agent MUST return:
  1. Evidence-tagged findings (`[CONFIRMED FROM SOURCE]`, `[CONFIRMED FROM DOCS]`, `[COMMUNITY-REPORTED]`, `[HYPOTHESIS]`, `[UNTESTED]`, `[EXPERIMENTALLY VERIFIED]`).
  2. Assumptions made.
  3. Unresolved questions / blockers.
  4. Exact commands executed and observed outputs (or explicit note that nothing was executed).
  5. Exact URLs, commit SHAs, versions, and hashes for external claims.

---

## 5. Verification Gates Before Merging Code (M1+)

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- For archive/download/diagnostics changes: verify zip-slip, SHA-256/SHA-512 rejection, and synthetic-secret redaction tests pass.
- For runtime/compatibility changes: record manual test results against [`docs/TESTING.md`](docs/TESTING.md) (never claim cross-distro or Steam Deck pass without running on that target).

---

## 6. Documentation Map

- [`docs/FEASIBILITY.md`](docs/FEASIBILITY.md) — Executive verdict, challenged assumptions, preliminary-finding checks, M0 Go/No-Go gates.
- [`docs/RESEARCH.md`](docs/RESEARCH.md) — Primary-source dossier (pinned commits, hashes, PE/ZIP audits, EN & JA sources, UMU/Flatpak/XIVLauncher.Core).
- [`docs/COMPATIBILITY.md`](docs/COMPATIBILITY.md) — Runtime comparison matrix, WoW64, media pipelines, env flag audit, Deck/Gamescope notes.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — 4-approach evaluation, tech stack evaluation, component diagram, XDG layout, packaging plan.
- [`docs/ROADMAP.md`](docs/ROADMAP.md) — MVP / Post-MVP / Long-Term feature split, M0–M5 milestones & estimates.
- [`docs/TESTING.md`](docs/TESTING.md) — 10-stage M0 PoC protocol, runtime benchmark matrix, CI tests, hardware & security matrix.
- [`docs/RISKS.md`](docs/RISKS.md) — Technical, legal, security, data-loss, UX, and supply-chain risk register + stop triggers.
- [`docs/UPSTREAM.md`](docs/UPSTREAM.md) — Complete upstream license ledger, clean-room rules, Approach D contribution playbook.
- [`docs/TASKS.md`](docs/TASKS.md) — Agent-ready backlog (`T-001` through `T-020`) with ownership & acceptance criteria.
