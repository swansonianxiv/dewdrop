#!/usr/bin/env bash
# Shared read-only and process helpers for DQXPenguin Milestone 0 PoC scripts.
# No eval, no shell string interpolation.

DQX_TRIAL_URL="https://download.dqx.jp/dqlaunc/DQXInstaller_ft.zip"
DQX_TRIAL_EXPECTED_BYTES=2980288520
DQX_POC_ROOT="${DQX_POC_ROOT:-$HOME/.local/share/dqxpenguin-poc}"
DQX_REL_DIR="drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X"
DQX_WIN_GAME_DIR='C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game'

REDACT="${REDACT:-0}"

redact_str() {
    local text="$1"
    if [[ "$REDACT" == "1" ]]; then
        if [[ -n "${HOME:-}" ]]; then
            text="${text//"$HOME"/<HOME>}"
        fi
        if [[ -n "${USER:-}" ]]; then
            text="${text//"$USER"/<USER>}"
        fi
    fi
    printf '%s' "$text"
}

log_info() { printf '[INFO] %s\n' "$(redact_str "$*")"; }
log_pass() { printf '[PASS] %s\n' "$(redact_str "$*")"; }
log_warn() { printf '[WARN] %s\n' "$(redact_str "$*")"; }
log_fail() { printf '[FAIL] %s\n' "$(redact_str "$*")"; }
log_err()  { printf '[ERR ] %s\n' "$(redact_str "$*")" >&2; }

detect_wine_wow64_mode() {
    if ! command -v wine >/dev/null 2>&1; then
        printf 'missing'
        return 0
    fi
    local has_x64_unix=0 has_x86_unix=0
    [[ -d /usr/lib/wine/x86_64-unix || -d /usr/lib64/wine/x86_64-unix ]] && has_x64_unix=1
    [[ -d /usr/lib32/wine/i386-unix || -d /usr/lib/wine/i386-unix || -d /usr/lib/i386-linux-gnu/wine/i386-unix ]] && has_x86_unix=1
    local has_x86_win=0
    [[ -d /usr/lib/wine/i386-windows || -d /usr/lib64/wine/i386-windows || -d /usr/lib/x86_64-linux-gnu/wine/i386-windows ]] && has_x86_win=1

    if [[ "$has_x64_unix" -eq 1 && "$has_x86_unix" -eq 0 && "$has_x86_win" -eq 1 ]]; then
        printf 'pure-wow64'
    elif [[ "$has_x64_unix" -eq 1 && "$has_x86_unix" -eq 1 ]]; then
        printf 'multilib-wow64'
    else
        printf 'unknown'
    fi
}

wine_recommended_arch() {
    local mode="$1"
    if [[ "$mode" == "pure-wow64" ]]; then
        printf 'win64'
    elif [[ "$mode" == "multilib-wow64" ]]; then
        # Wine 11+ multilib selects new WoW64 explicitly via WINEARCH=wow64.
        local ver_major
        ver_major="$(wine --version 2>/dev/null | sed -n 's/^wine-\([0-9][0-9]*\)\..*/\1/p' | head -n 1 || true)"
        if [[ -n "$ver_major" && "$ver_major" -ge 11 ]]; then
            printf 'wow64'
        else
            printf 'win64'
        fi
    else
        printf 'win64'
    fi
}

has_ja_jp_locale() {
    locale -a 2>/dev/null | grep -iqE '^ja_JP\.utf-?8$'
}

discover_proton_dirs() {
    local search_roots=(
        "/usr/share/steam/compatibilitytools.d"
        "${HOME}/.local/share/Steam/compatibilitytools.d"
        "${HOME}/.steam/root/compatibilitytools.d"
        "${DQX_POC_ROOT}/runtimes"
    )
    local seen=""
    local root entry canon
    for root in "${search_roots[@]}"; do
        [[ -d "$root" ]] || continue
        for entry in "$root"/*; do
            [[ -d "$entry" && -f "$entry/proton" ]] || continue
            canon="$(realpath "$entry" 2>/dev/null || printf '%s' "$entry")"
            if [[ ":$seen:" != *":$canon:"* ]]; then
                seen="${seen}:${canon}"
                printf '%s\n' "$canon"
            fi
        done
    done
}

pick_default_proton() {
    local candidates=()
    local line
    while IFS= read -r line; do
        [[ -n "$line" ]] && candidates+=("$line")
    done < <(discover_proton_dirs)

    if [[ "${#candidates[@]}" -eq 0 ]]; then
        return 1
    fi

    local p name
    for p in "${candidates[@]}"; do
        name="$(basename "$p")"
        if [[ "$name" == *"proton-cachyos"* || "$name" == *"Proton-CachyOS"* ]]; then
            printf '%s' "$p"
            return 0
        fi
    done
    for p in "${candidates[@]}"; do
        name="$(basename "$p")"
        if [[ "$name" == GE-Proton11* ]]; then
            printf '%s' "$p"
            return 0
        fi
    done
    printf '%s' "${candidates[0]}"
}

resolve_prefix_drive_c() {
    local prefix_dir="$1"
    if [[ -d "$prefix_dir/pfx/drive_c" && ! -L "$prefix_dir/pfx" ]]; then
        printf '%s' "$prefix_dir/pfx/drive_c"
    else
        printf '%s' "$prefix_dir/drive_c"
    fi
}

check_disk_gb() {
    local path="$1"
    while [[ ! -e "$path" && "$path" != "/" ]]; do
        path="$(dirname "$path")"
    done
    df -BG --output=avail "$path" 2>/dev/null | tail -n 1 | tr -dc '0-9'
}

acquire_prefix_lock() {
    local prefix_dir="$1"
    mkdir -p "$prefix_dir"
    exec 9>"$prefix_dir/.dqxpenguin.lock"
    if ! flock -n 9; then
        log_err "Prefix is locked by another process: $prefix_dir/.dqxpenguin.lock"
        exit 1
    fi
}

check_easy_play_data() {
    local drive_c="$1"
    local hit
    for hit in "$drive_c"/users/*/Documents/"My Games"/"DRAGON QUEST X"; do
        if [[ -d "$hit" ]]; then
            printf '%s' "$hit"
            return 0
        fi
    done
    return 1
}

check_python_310_plus() {
    if ! command -v python3 >/dev/null 2>&1; then
        return 1
    fi
    python3 -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 10) else 1)' 2>/dev/null
}
