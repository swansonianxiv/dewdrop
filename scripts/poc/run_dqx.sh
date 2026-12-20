#!/usr/bin/env bash
# T-002 (Part 2): Reproducible PoC updater / config / gameplay launcher for base DQX.
# Translation / DQXClarity (T-003) is intentionally deferred until core code is underway.
# Zero eval, zero shell string interpolation.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib_common.sh
source "$SCRIPT_DIR/lib_common.sh"

BACKEND=""
PROTON_PATH=""
PREFIX_DIR=""
RUN_CONFIG=0
USE_GAMESCOPE=0
DXVK_DEVICE=""
DRI_PRIME_VAL=""
ENABLE_PROTON_LOG=0
USE_WINED3D=0
NO_RELAUNCH_PROMPT=0

usage() {
    cat <<'EOF'
Usage: run_dqx.sh [options]

Launch Dragon Quest X Online (Boot/DQXBoot.exe or Game/DQXConfig.exe) inside an
existing isolated WoW64 prefix.

Options:
  --backend <umu|wine>     Compatibility backend (auto-selects umu if available).
  --proton <path>          Proton directory for --backend umu (auto-picks CachyOS/GE-11).
  --prefix <dir>           Prefix directory (default: $DQX_POC_ROOT/prefixes/<backend>-default).
  --config                 Launch Game/DQXConfig.exe instead of Boot/DQXBoot.exe.
  --gamescope              Launch inside nested 'gamescope -W 1280 -H 800'.
  --dxvk-device <substr>   Set DXVK_FILTER_DEVICE_NAME (e.g. '9070' on dual-GPU hosts).
  --dri-prime <value>      Set DRI_PRIME (e.g. '1').
  --proton-log             Opt-in PROTON_LOG=1 into $DQX_POC_ROOT/logs.
  --wined3d                Force PROTON_USE_WINED3D=1 (A/B test WineD3D vs DXVK on Proton).
  --no-relaunch-prompt     Exit immediately after the launcher returns.
  -h, --help               Show this help message and exit.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --backend)
            [[ $# -ge 2 ]] || { log_err "--backend requires umu or wine"; exit 2; }
            BACKEND="$2"; shift 2 ;;
        --proton)
            [[ $# -ge 2 ]] || { log_err "--proton requires a path"; exit 2; }
            PROTON_PATH="$2"; shift 2 ;;
        --prefix)
            [[ $# -ge 2 ]] || { log_err "--prefix requires a path"; exit 2; }
            PREFIX_DIR="$2"; shift 2 ;;
        --config)
            RUN_CONFIG=1; shift ;;
        --gamescope)
            USE_GAMESCOPE=1; shift ;;
        --dxvk-device)
            [[ $# -ge 2 ]] || { log_err "--dxvk-device requires a substring"; exit 2; }
            DXVK_DEVICE="$2"; shift 2 ;;
        --dri-prime)
            [[ $# -ge 2 ]] || { log_err "--dri-prime requires a value"; exit 2; }
            DRI_PRIME_VAL="$2"; shift 2 ;;
        --proton-log)
            ENABLE_PROTON_LOG=1; shift ;;
        --wined3d)
            USE_WINED3D=1; shift ;;
        --no-relaunch-prompt)
            NO_RELAUNCH_PROMPT=1; shift ;;
        -h|--help)
            usage; exit 0 ;;
        *)
            log_err "Unknown option: $1"
            usage >&2
            exit 2 ;;
    esac
done

if [[ -z "$BACKEND" ]]; then
    if command -v umu-run >/dev/null 2>&1 && pick_default_proton >/dev/null 2>&1; then
        BACKEND="umu"
    elif command -v wine >/dev/null 2>&1; then
        BACKEND="wine"
    else
        log_err "No usable backend found (need umu-run + Proton, or wine)."
        exit 1
    fi
fi

if [[ "$BACKEND" != "umu" && "$BACKEND" != "wine" ]]; then
    log_err "Invalid backend '$BACKEND' (expected 'umu' or 'wine')."
    exit 2
fi

if [[ "$BACKEND" == "umu" ]]; then
    command -v umu-run >/dev/null 2>&1 || { log_err "umu-run not found on PATH"; exit 1; }
    if [[ -z "$PROTON_PATH" ]]; then
        PROTON_PATH="$(pick_default_proton)" || { log_err "No Proton build found; specify --proton <dir>"; exit 1; }
    fi
    PROTON_PATH="$(realpath "$PROTON_PATH")"
    [[ -f "$PROTON_PATH/proton" ]] || { log_err "Invalid Proton directory: $PROTON_PATH"; exit 1; }
else
    command -v wine >/dev/null 2>&1 || { log_err "wine not found on PATH"; exit 1; }
fi

if [[ -z "$PREFIX_DIR" ]]; then
    PREFIX_DIR="$DQX_POC_ROOT/prefixes/${BACKEND}-default"
fi
[[ -d "$PREFIX_DIR" ]] || { log_err "Prefix does not exist: $PREFIX_DIR (run install_dqx.sh first)"; exit 1; }
PREFIX_DIR="$(realpath "$PREFIX_DIR")"

if [[ "$USE_GAMESCOPE" -eq 1 ]]; then
    command -v gamescope >/dev/null 2>&1 || { log_err "--gamescope requested, but gamescope is not installed"; exit 1; }
fi

acquire_prefix_lock "$PREFIX_DIR"

drive_c="$(resolve_prefix_drive_c "$PREFIX_DIR")"
dqx_dir="$drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X"

if [[ "$RUN_CONFIG" -eq 1 ]]; then
    work_dir="$dqx_dir/Game"
    target_exe="$work_dir/DQXConfig.exe"
else
    work_dir="$dqx_dir/Boot"
    target_exe="$work_dir/DQXBoot.exe"
fi

[[ -f "$target_exe" ]] || { log_err "Executable not found: $target_exe"; exit 1; }

run_env=(
    "WINEPREFIX=$PREFIX_DIR"
    "WINEPATH=$DQX_WIN_GAME_DIR"
)

if has_ja_jp_locale; then
    run_env+=("LANG=ja_JP.UTF-8" "LC_ALL=ja_JP.UTF-8")
else
    log_warn "ja_JP.UTF-8 locale is missing on host; Japanese launcher dialogs may show '????'."
fi

if [[ -n "$DXVK_DEVICE" ]]; then
    run_env+=("DXVK_FILTER_DEVICE_NAME=$DXVK_DEVICE")
fi
if [[ -n "$DRI_PRIME_VAL" ]]; then
    run_env+=("DRI_PRIME=$DRI_PRIME_VAL")
fi

if [[ "$BACKEND" == "umu" ]]; then
    run_env+=(
        "PROTONPATH=$PROTON_PATH"
        "GAMEID=umu-default"
        "PROTON_USE_WOW64=1"
        "PROTON_VERB=waitforexitandrun"
    )
    [[ "$USE_WINED3D" -eq 1 ]] && run_env+=("PROTON_USE_WINED3D=1")
    if [[ "$ENABLE_PROTON_LOG" -eq 1 ]]; then
        mkdir -p "$DQX_POC_ROOT/logs"
        run_env+=("PROTON_LOG=1" "PROTON_LOG_DIR=$DQX_POC_ROOT/logs")
    fi
else
    wow64_mode="$(detect_wine_wow64_mode)"
    wine_arch="$(wine_recommended_arch "$wow64_mode")"
    run_env+=("WINEARCH=$wine_arch")
fi

cmd=()
if [[ "$USE_GAMESCOPE" -eq 1 ]]; then
    cmd+=(gamescope -W 1280 -H 800 --)
fi
if [[ "$BACKEND" == "umu" ]]; then
    cmd+=(umu-run "$target_exe")
else
    cmd+=(wine "$target_exe")
fi

log_info "Backend: $BACKEND | Prefix: $PREFIX_DIR"
[[ "$BACKEND" == "umu" ]] && log_info "Proton: $PROTON_PATH"
log_info "CWD: $work_dir"
log_info "Target: $target_exe"
log_info "WINEPATH: $DQX_WIN_GAME_DIR"
if easy_path="$(check_easy_play_data "$drive_c")"; then
    log_warn "Easy Play / local save data detected at: $easy_path (do NOT wipe this prefix without backing it up!)"
fi

cd "$work_dir"
attempt=1
while true; do
    log_info "Launching (attempt #$attempt)..."
    set +e
    env "${run_env[@]}" "${cmd[@]}"
    rc=$?
    set -e
    log_info "Process exited with code $rc."

    if [[ "$RUN_CONFIG" -eq 1 || "$NO_RELAUNCH_PROMPT" -eq 1 || ! -t 0 ]]; then
        exit "$rc"
    fi

    printf '\n'
    log_info "Note: On first launch, DQXBoot.exe often self-updates and exits (or shows transient DQ-10009)."
    read -r -p "Relaunch DQXBoot.exe in the same prefix? [y/N]: " reply
    case "$reply" in
        [Yy]|[Yy][Ee][Ss])
            attempt=$((attempt + 1))
            ;;
        *)
            exit "$rc"
            ;;
    esac
done
