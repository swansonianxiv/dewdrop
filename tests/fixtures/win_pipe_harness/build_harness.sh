#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

repo_root=$(cd -- "$(dirname -- "$0")/../../.." && pwd)
out=${PIPE_HARNESS_BIN:-$repo_root/target/win_pipe_harness}

case "${PIPE_HARNESS_CC:-}" in
    "")
        if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
            compiler=(x86_64-w64-mingw32-gcc)
        elif command -v winegcc >/dev/null 2>&1; then
            compiler=(winegcc -b x86_64-w64-mingw32)
        else
            echo "ERROR: neither x86_64-w64-mingw32-gcc nor winegcc was found in PATH" >&2
            exit 1
        fi
        ;;
    mingw)
        compiler=(x86_64-w64-mingw32-gcc)
        ;;
    winegcc)
        compiler=(winegcc -b x86_64-w64-mingw32)
        ;;
    *)
        echo "ERROR: invalid PIPE_HARNESS_CC='${PIPE_HARNESS_CC}' (expected 'mingw' or 'winegcc')" >&2
        exit 2
        ;;
esac

if ! command -v "${compiler[0]}" >/dev/null 2>&1; then
    echo "ERROR: compiler '${compiler[0]}' not found in PATH" >&2
    exit 1
fi

mkdir -p -- "$out"
for name in pipe_server pipe_client; do
    exe="$out/${name}.exe"
    "${compiler[@]}" -Wall -Werror \
        "$repo_root/tests/fixtures/win_pipe_harness/${name}.c" \
        -o "$exe" -ladvapi32
    if command -v file >/dev/null 2>&1; then
        desc=$(file --brief -- "$exe")
        printf '%s: %s\n' "$exe" "$desc"
        if [[ $desc != *PE32+* || $desc != *x86-64* ]]; then
            echo "ERROR: expected standalone x86-64 PE32+ executable, got: $desc" >&2
            exit 1
        fi
    fi
done
