<p align="center">
  <img src="assets/icon.svg" width="72" height="72" alt="Dewdrop icon">
</p>

<h1 align="center">Dewdrop</h1>

<p align="center">
  A native Linux launcher for <strong>Dragon Quest X Online</strong>, with optional English translation support.
</p>

<p align="center">
  <a href="https://github.com/swansonianxiv/dewdrop/actions/workflows/ci.yml"><img src="https://github.com/swansonianxiv/dewdrop/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later"></a>
</p>

---

Dewdrop makes it easy to install, update, and play *Dragon Quest X Online* on Linux without manually configuring Wine, Proton, Winetricks, or launch commands.

## Features

- **Guided setup wizard:** Walks you step by step through choosing a game folder, setting up the Free Trial or an existing install, and navigating the Japanese installer windows with an inline English **"What to Click"** guide.
- **Optional English translation:** Helps set up [`dqxclarity`](https://github.com/dqx-translation-project/dqxclarity) in its own isolated folder, supports all of `dqxclarity`'s translation providers, and helps recover English menus after game updates.
- **Automatic Linux compatibility:** Runs the game through `umu-launcher` / Proton or System Wine with Japanese locale handling and GPU selection for dual-GPU laptops and desktops.
- **Customizable desktop interface:** Includes live *Dragon Quest X* Hiroba event banners, 6 RPG-inspired themes, an optional retro pixel font (`DotGothic16`), and adjustable UI scaling.
- **Built-in troubleshooting & safe uninstall:** Generates privacy-redacted diagnostic reports you can preview before sharing, and protects local save folders from accidental deletion.

## Current Status

Dewdrop is currently in **early alpha**:

- Base gameplay (Free Trial installation, patching, cutscenes, audio, and 3D gameplay) and live English translation via `dqxclarity` have been verified on Arch-based Linux (`x86_64`, CachyOS + AMD GPU).
- Testing on Ubuntu, Fedora, and Steam Deck hardware is still in progress.

## Getting Started

### Download (AppImage / Tarball)

Prebuilt Linux releases (AppImage and `.tar.gz`) will be posted on the [GitHub Releases](https://github.com/swansonianxiv/dewdrop/releases) page once tagged. See [Install Notes](packaging/README.md) for AppImage and tarball instructions.

### Build from Source

You'll need Rust (`1.89+`) and Cargo installed:

```sh
git clone https://github.com/swansonianxiv/dewdrop.git
cd dewdrop
cargo run --release -p dewdrop-gui
```

If the window doesn't render properly on your GPU, you can launch with software rendering:

```sh
ICED_BACKEND=tiny-skia cargo run --release -p dewdrop-gui
```

## Good to Know Before Playing

- **Official game & account required:** Dewdrop launches the official Square Enix installer and launcher. It does not bundle game files, bypass authentication or regional restrictions, or redistribute `dqxclarity` or translation packs—those are downloaded from their official sources when you choose to install them.
- **Your credentials stay private:** Dewdrop never reads, modifies, copies, or exports your Square Enix login, saved cookies, or translation API keys.
- **Back up Easy Play (`かんたんプレイ`) characters:** Unregistered Easy Play characters are stored locally inside your game folder and are permanently lost if that folder is deleted. Link your character to a Square Enix account if you want to keep it long-term.

## Need Help?

Open an issue on [GitHub Issues](https://github.com/swansonianxiv/dewdrop/issues). You can use the **Diagnostics** tab inside Dewdrop to generate and review a redacted system summary to attach to your report. Please never share passwords, API keys, or `user_settings.ini`.

## For Developers

Technical documentation, architecture notes, compatibility research, and the roadmap live in [`docs/`](docs/):

- [Architecture](docs/ARCHITECTURE.md) · [Compatibility](docs/COMPATIBILITY.md) · [Roadmap](docs/ROADMAP.md) · [Testing](docs/TESTING.md) · [Upstream & Licensing](docs/UPSTREAM.md)

## License

Dewdrop is open-source software licensed under the **GNU General Public License v3.0 or later** — see [LICENSE](LICENSE).  
The included `DotGothic16` font is licensed under the **SIL Open Font License 1.1** — see [DotGothic16-OFL.txt](crates/dewdrop-gui/assets/fonts/DotGothic16-OFL.txt).

*Dewdrop is an independent community project and is not affiliated with or endorsed by Square Enix.*
