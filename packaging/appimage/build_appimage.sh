#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd -- "$(dirname -- "$0")/../.." && pwd)
VERSION=${1:?usage: build_appimage.sh <version> <bin_dir> <out_path> [appimagetool]}
BIN_DIR=${2:?usage: build_appimage.sh <version> <bin_dir> <out_path> [appimagetool]}
OUT_PATH=${3:?usage: build_appimage.sh <version> <bin_dir> <out_path> [appimagetool]}
APPIMAGETOOL=${4:-appimagetool}
RUNTIME_FILE=${5:-}

for bin in dqxpenguin-gui dqxpenguin-cli; do
    if [[ ! -x "$BIN_DIR/$bin" ]]; then
        printf 'missing executable: %s\n' "$BIN_DIR/$bin" >&2
        exit 1
    fi
done

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

APPDIR="$WORK/DQXPenguin.AppDir"
mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
    "$APPDIR/usr/share/licenses/dqxpenguin"

install -m 0755 "$BIN_DIR/dqxpenguin-gui" "$APPDIR/usr/bin/dqxpenguin-gui"
install -m 0755 "$BIN_DIR/dqxpenguin-cli" "$APPDIR/usr/bin/dqxpenguin-cli"
install -m 0755 "$ROOT/packaging/appimage/AppRun" "$APPDIR/AppRun"
install -m 0644 "$ROOT/packaging/dqxpenguin.desktop" "$APPDIR/dqxpenguin.desktop"
install -m 0644 "$ROOT/packaging/dqxpenguin.desktop" "$APPDIR/usr/share/applications/dqxpenguin.desktop"
install -m 0644 "$ROOT/assets/icon.svg" "$APPDIR/dqxpenguin.svg"
install -m 0644 "$ROOT/assets/icon.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/dqxpenguin.svg"
install -m 0644 "$ROOT/LICENSE" "$APPDIR/usr/share/licenses/dqxpenguin/LICENSE"
install -m 0644 "$ROOT/crates/dqxpenguin-gui/assets/fonts/DotGothic16-OFL.txt" "$APPDIR/usr/share/licenses/dqxpenguin/DotGothic16-OFL.txt"

if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w 256 -h 256 "$ROOT/assets/icon.svg" -o "$APPDIR/usr/share/icons/hicolor/256x256/apps/dqxpenguin.png"
    cp "$APPDIR/usr/share/icons/hicolor/256x256/apps/dqxpenguin.png" "$APPDIR/.DirIcon"
else
    cp "$ROOT/assets/icon.svg" "$APPDIR/.DirIcon"
fi

# AppImage embeds the versioned name cleanly; NO_STRIP avoids corrupting Rust/glibc ELFs.
mkdir -p "$(dirname -- "$OUT_PATH")"
export ARCH=x86_64
export NO_STRIP=true
export APPIMAGE_EXTRACT_AND_RUN=1
TOOL_ARGS=()
if [[ -n "$RUNTIME_FILE" ]]; then
    TOOL_ARGS+=(--runtime-file "$RUNTIME_FILE")
fi
export VERSION
"$APPIMAGETOOL" "${TOOL_ARGS[@]}" "$APPDIR" "$OUT_PATH"
chmod 0755 "$OUT_PATH"
