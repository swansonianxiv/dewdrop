# DQXPenguin — Milestone 0a PoC Runbook (`T-001` & `T-002`)

Base *Dragon Quest X Online* proof-of-concept scripts only. **Live translation / DQXClarity (`T-003`) is intentionally deferred** until Milestone 1 Rust core code is underway.

Zero `eval`, zero shell string interpolation, isolated prefixes under `~/.local/share/dqxpenguin-poc/`.

## 1. Run Pre-Flight Diagnostics (`T-001`)

```bash
./scripts/poc/check_env.sh
# Shareable output (scrubs username and $HOME):
./scripts/poc/check_env.sh --redacted
```

### Optional host preparation (CachyOS / Arch)
- **Japanese locale** (prevents `????` mojibake in Japanese installer/launcher dialogs):
  1. Uncomment `ja_JP.UTF-8 UTF-8` in `/etc/locale.gen`
  2. Run `sudo locale-gen`
- **Plain Wine HTML news panels** (only needed if testing `--backend wine`):
  Install `wine-gecko` so `DQXLauncher.exe` renders news text instead of blank panels.

## 2. Profile A — UMU + Proton-CachyOS SLR (`11.0-20261204-slr`, default on this host)

```bash
# 1. Provision isolated prefix & run official trial installer (~2.98 GB download)
./scripts/poc/install_dqx.sh \
  --backend umu \
  --proton /usr/share/steam/compatibilitytools.d/proton-cachyos-slr \
  --dxvk-device "9070"

# 2. Patch (expect first self-update exit -> answer 'y' to relaunch) & reach 3D gameplay
./scripts/poc/run_dqx.sh \
  --backend umu \
  --proton /usr/share/steam/compatibilitytools.d/proton-cachyos-slr \
  --dxvk-device "9070"

# Optional: test GE-Proton11-17 separately
./scripts/poc/install_dqx.sh \
  --backend umu \
  --proton "$HOME/.local/share/Steam/compatibilitytools.d/GE-Proton11-17-x86_64" \
  --prefix "$HOME/.local/share/dqxpenguin-poc/prefixes/umu-ge11-17" \
  --skip-download \
  --dxvk-device "9070"
```

## 3. Profile B — Plain Wine `11.23` (pure new-WoW64 + host GStreamer)

```bash
./scripts/poc/install_dqx.sh --backend wine --install-fonts
./scripts/poc/run_dqx.sh --backend wine
```

## 4. Handheld Layout / Gamescope & Config Helpers

```bash
# Launch DQXConfig.exe (check XInput / resolution / TSF)
./scripts/poc/run_dqx.sh --config

# Test 1280x800 nested Gamescope (approximates Steam Deck resolution/compositor locally)
./scripts/poc/run_dqx.sh --gamescope --dxvk-device "9070"

# A/B test WineD3D on Proton if DXVK shows an issue
./scripts/poc/run_dqx.sh --wined3d --dxvk-device "9070"

# Install a user-owned expansion into the SAME prefix later
./scripts/poc/install_dqx.sh --backend umu --expansion-exe /path/to/Setup.exe
```

## 5. Japanese-to-English Click Guide

### Trial Installer (`DQXInstaller_ft.exe`)
- **`一括インストール`** — Bulk Install (installs Versions 1–4 in sequence)
- **`一括アンインストール`** (red button) — Bulk Uninstall (**do NOT click**)
- **`完了` / `OK`** — Finish / Confirm completion popup
- **`[×] 終了する`** (bottom-right) — Exit installer cleanly

### Updater, Settings & Launcher (`DQXBoot.exe` / `DQXConfig.exe` / `DQXLauncher.exe`)
- **`はい` / `OK`** — Yes / Confirm self-update or default settings (`DQXConfig.exe`)
- **`同意する` → `次へ`** — Agree → Next (EULA / terms dialogs, if shown)
- **`バージョンアップ進行状況`** — Version Up (Patch) Progress
- **`キャンセル`** — Cancel (leave patching running; resumable if interrupted)
- **`コンフィグ`** (purple Dracky, right sidebar) — Open `DQXConfig.exe` (resolution / 60 FPS / controller)
- **`タイトルムービーを再生する`** — Replay title movie
- **`プレイ`** — Play
- **`スクウェア・エニックス アカウントでプレイ`** — Log in with a registered Square Enix Account
- **`かんたんプレイ`** — Easy Play (local unlinked trial account — **permanently lost if prefix is deleted!**)

## 6. Stages S1–S4 Checklist (`[EXPERIMENTALLY VERIFIED]` PASS — 2026-12-19)

Verified on `umu-run 1.4.3` + `cachyos-11.0-20261204-slr` (CachyOS RX 9070 XT, minimal flags — see [M0a-base-dqx.md](../../docs/poc-results/M0a-base-dqx.md)):

- [x] **S1:** Clean isolated prefix created (new WoW64 active; zero `winetricks`/host `ja_JP.UTF-8` required)
- [x] **S2:** `DQXInstaller_ft.exe` finished cleanly with crisp Japanese UI (`Boot/DQXBoot.exe` & `Game/DQXGame.exe` present)
- [x] **S3:** `DQXBoot.exe` self-update succeeded (`8.1.347803.1 / 1.6.97629.0`), HTML banners & music worked, all 47 patches finished
- [x] **S4:** Login succeeded, opening movie rendered **with audio**, playable 3D zone reached, walking/camera/controller/chat typing/audio confirmed working
