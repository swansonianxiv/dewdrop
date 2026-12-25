# Dewdrop Packaging (Alpha)

Release builds contain **only** Dewdrop (`dewdrop-gui`, `dewdrop-cli`), license, desktop entry, and icon. No Square Enix game files, `dqxclarity` binaries, DragonHook `version.dll`, or `.clpk` language packs are bundled.

## Tarball

```sh
tar -xzf dewdrop-<version>-x86_64-unknown-linux-gnu.tar.gz
install -m 0755 dewdrop-<version>-x86_64-unknown-linux-gnu/dewdrop-{gui,cli} ~/.local/bin/
install -m 0644 dewdrop-<version>-x86_64-unknown-linux-gnu/dewdrop.desktop ~/.local/share/applications/
install -m 0644 dewdrop-<version>-x86_64-unknown-linux-gnu/dewdrop.svg ~/.local/share/icons/hicolor/scalable/apps/
```

## AppImage

```sh
chmod +x Dewdrop-<version>-x86_64.AppImage
./Dewdrop-<version>-x86_64.AppImage
```

On systems without FUSE (containers or minimal installs):

```sh
./Dewdrop-<version>-x86_64.AppImage --appimage-extract-and-run
```

## Notes

- **UMU zipapp fallback:** requires host Python 3.10+ (`AppRun` prints a non-blocking warning if missing or older).
- **Software rendering fallback:** set `ICED_BACKEND=tiny-skia` if GPU rendering is unavailable.
- **License:** GPL-3.0-or-later.
