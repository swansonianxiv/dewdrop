#!/usr/bin/env bash
# Clean-profile smoke test for release artifacts. No game files needed.
set -euo pipefail
if [[ $# != 2 ]]; then
  echo "Usage: $0 <release-artifact-directory> <diagnostics-directory>" >&2
  exit 2
fi
artifacts=$(realpath "$1")
mkdir -p "$2"
logs=$(realpath "$2")
work=$(mktemp -d)
xvfb_pid=""
app_pid=""

stop_app() {
  if [[ -n "$app_pid" ]]; then
    kill -TERM -- "-$app_pid" 2>/dev/null || true
    for _ in {1..10}; do
      kill -0 -- "-$app_pid" 2>/dev/null || break
      sleep 0.2
    done
    kill -KILL -- "-$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    app_pid=""
  fi
}
cleanup() {
  status=$?
  trap - EXIT
  stop_app
  if [[ -n "$xvfb_pid" ]]; then
    kill "$xvfb_pid" 2>/dev/null || true
    wait "$xvfb_pid" 2>/dev/null || true
  fi
  rm -rf "$work"
  if (( status != 0 )); then
    echo "Smoke test failed; inspect the logs." >&2
    for log in "$logs"/*.log; do
      [[ -f "$log" ]] && { echo "--- $log"; tail -n 100 "$log"; }
    done
  fi
  exit "$status"
}
trap cleanup EXIT

(cd "$artifacts" && sha256sum --strict -c SHA256SUMS.txt) | tee "$logs/checksums.log"
shopt -s nullglob
images=("$artifacts"/Dewdrop-*-x86_64.AppImage)
tarballs=("$artifacts"/dewdrop-*-x86_64-unknown-linux-gnu.tar.gz)
if (( ${#images[@]} != 1 || ${#tarballs[@]} != 1 )); then
  echo "Expected exactly one AppImage and one tarball." >&2
  exit 1
fi
image="$work/$(basename "${images[0]}")"
cp "${images[0]}" "$image"
chmod +x "$image"
mkdir "$work/tarball" "$work/extract"
tar -xzf "${tarballs[0]}" -C "$work/tarball" --strip-components=1
(cd "$work/extract" && "$image" --appimage-extract >/dev/null)
appimage_cli="$work/extract/squashfs-root/usr/bin/dewdrop-cli"
tarball_cli="$work/tarball/dewdrop-cli"
expected=$(basename "$image")
expected=${expected#Dewdrop-}
expected=${expected%-x86_64.AppImage}
for cli in "$appimage_cli" "$tarball_cli"; do
  actual=$("$cli" --version)
  printf '%s: %s\n' "$cli" "$actual" | tee -a "$logs/cli.log"
  [[ "$actual" == "dewdrop-cli $expected" ]]
done

# Start an isolated X11 display on an automatically allocated number.
Xvfb -displayfd 3 -screen 0 1280x960x24 -nolisten tcp \
  3>"$work/display" >"$logs/xvfb.log" 2>&1 &
xvfb_pid=$!
for _ in {1..50}; do
  [[ -s "$work/display" ]] && break
  kill -0 "$xvfb_pid" 2>/dev/null || exit 1
  sleep 0.2
done
[[ -s "$work/display" ]]
export DISPLAY=":$(cat "$work/display")"
unset WAYLAND_DISPLAY
export XDG_SESSION_TYPE=x11
export ICED_BACKEND=tiny-skia
export LIBGL_ALWAYS_SOFTWARE=1
export LC_ALL=C.UTF-8

visible_window() {
  local tree id
  tree=$(xwininfo -root -tree 2>/dev/null) || return 1
  # Match the ASCII prefix of the window title, independent of locale encoding.
  id=$(awk '$1 ~ /^0x/ && /"Dewdrop/ {print $1; exit}' <<<"$tree")
  [[ -n "$id" ]] || return 1
  xwininfo -id "$id" >"$1" 2>/dev/null &&
    grep -q 'Map State: IsViewable' "$1"
}

smoke_gui() {
  local label=$1
  shift
  # Separate profiles keep prior settings and Wine prefixes out of the test.
  export HOME="$work/$label/home"
  export XDG_CONFIG_HOME="$HOME/config" XDG_DATA_HOME="$HOME/data"
  export XDG_CACHE_HOME="$HOME/cache" XDG_STATE_HOME="$HOME/state"
  export XDG_RUNTIME_DIR="$HOME/runtime"
  mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR"
  chmod 700 "$XDG_RUNTIME_DIR"
  setsid dbus-run-session -- "$@" >"$logs/$label.log" 2>&1 &
  app_pid=$!
  # A timeout alone is not enough: a visible window must appear.
  local found=false
  for _ in {1..60}; do
    if ! kill -0 "$app_pid" 2>/dev/null; then
      echo "$label exited before creating its window." >&2
      return 1
    fi
    if visible_window "$logs/$label-window.log"; then
      found=true
      break
    fi
    sleep 0.5
  done
  if [[ "$found" != true ]]; then
    echo "$label window did not become visible within 30 seconds." >&2
    return 1
  fi
  sleep 3
  kill -0 "$app_pid" 2>/dev/null
  visible_window "$logs/$label-window.log"
  echo "$label: visible window and process remained alive."
  stop_app
}
smoke_gui appimage "$image" --appimage-extract-and-run
smoke_gui tarball "$work/tarball/dewdrop-gui"
