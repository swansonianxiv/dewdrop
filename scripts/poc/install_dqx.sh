#!/usr/bin/env bash
# T-002 (Part 1): Reproducible PoC prefix provisioning & official DQX installer.
# Base game only (translation/DQXClarity T-003 is deferred per user request).
# Zero eval, zero shell string interpolation.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib_common.sh
source "$SCRIPT_DIR/lib_common.sh"

BACKEND=""
PROTON_PATH=""
PREFIX_DIR=""
INSTALLER_ZIP=""
SKIP_DOWNLOAD=0
EXPANSION_EXE=""
INSTALL_FONTS=""
USE_GAMESCOPE=0
DXVK_DEVICE=""
DRI_PRIME_VAL=""
FORCE_LOW_DISK=0

usage() {
    cat <<'EOF'
Usage: install_dqx.sh [options]

Provision an isolated WoW64 prefix and run the official Dragon Quest X Online
free trial installer (or a user-supplied expansion installer in the same prefix).

Options:
  --backend <umu|wine>     Compatibility backend (auto-selects umu if available).
  --proton <path>          Proton directory for --backend umu (auto-picks CachyOS/GE-11).
  --prefix <dir>           Prefix directory (default: $DQX_POC_ROOT/prefixes/<backend>-default).
  --installer-zip <path>   Use an existing local DQXInstaller_ft.zip.
  --skip-download          Reuse cached $DQX_POC_ROOT/cache/DQXInstaller_ft.zip.
  --expansion-exe <path>   Run a user-supplied expansion Setup.exe / DQXVerNInstaller.exe
                           inside the EXISTING prefix (skips trial download).
  --install-fonts          Run 'winetricks -q fakejapanese_ipamona' before installing.
  --no-fonts               Skip winetricks font install.
  --gamescope              Launch inside nested 'gamescope -W 1280 -H 800'.
  --dxvk-device <substr>   Set DXVK_FILTER_DEVICE_NAME (e.g. '9070' on dual-GPU hosts).
  --dri-prime <value>      Set DRI_PRIME (e.g. '1').
  --force-low-disk         Proceed even if free disk space is < 48 GiB.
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
        --installer-zip)
            [[ $# -ge 2 ]] || { log_err "--installer-zip requires a path"; exit 2; }
            INSTALLER_ZIP="$2"; shift 2 ;;
        --skip-download)
            SKIP_DOWNLOAD=1; shift ;;
        --expansion-exe)
            [[ $# -ge 2 ]] || { log_err "--expansion-exe requires a path"; exit 2; }
            EXPANSION_EXE="$2"; shift 2 ;;
        --install-fonts)
            INSTALL_FONTS=1; shift ;;
        --no-fonts)
            INSTALL_FONTS=0; shift ;;
        --gamescope)
            USE_GAMESCOPE=1; shift ;;
        --dxvk-device)
            [[ $# -ge 2 ]] || { log_err "--dxvk-device requires a substring"; exit 2; }
            DXVK_DEVICE="$2"; shift 2 ;;
        --dri-prime)
            [[ $# -ge 2 ]] || { log_err "--dri-prime requires a value"; exit 2; }
            DRI_PRIME_VAL="$2"; shift 2 ;;
        --force-low-disk)
            FORCE_LOW_DISK=1; shift ;;
        -h|--help)
            usage; exit 0 ;;
        *)
            log_err "Unknown option: $1"
            usage >&2
            exit 2 ;;
    esac
done

# Auto-select backend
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
    [[ -f "$PROTON_PATH/proton" ]] || { log_err "Invalid Proton directory (missing proton script): $PROTON_PATH"; exit 1; }
    [[ -z "$INSTALL_FONTS" ]] && INSTALL_FONTS=0
else
    command -v wine >/dev/null 2>&1 || { log_err "wine not found on PATH"; exit 1; }
    [[ -z "$INSTALL_FONTS" ]] && INSTALL_FONTS=1
fi

if [[ -z "$PREFIX_DIR" ]]; then
    PREFIX_DIR="$DQX_POC_ROOT/prefixes/${BACKEND}-default"
fi
mkdir -p "$PREFIX_DIR" "$DQX_POC_ROOT/cache" "$DQX_POC_ROOT/logs"
PREFIX_DIR="$(realpath "$PREFIX_DIR")"

if [[ "$USE_GAMESCOPE" -eq 1 ]]; then
    command -v gamescope >/dev/null 2>&1 || { log_err "--gamescope requested, but gamescope is not installed"; exit 1; }
fi

acquire_prefix_lock "$PREFIX_DIR"

# Disk check (skip only when installing an expansion over an existing install? Still warn!)
avail_gb="$(check_disk_gb "$PREFIX_DIR")"
if [[ -n "$avail_gb" ]]; then
    if [[ "$avail_gb" -lt 48 && "$FORCE_LOW_DISK" -ne 1 ]]; then
        log_err "Insufficient disk space (${avail_gb} GiB free < 48 GiB required). Use --force-low-disk to override."
        exit 1
    elif [[ "$avail_gb" -lt 60 ]]; then
        log_warn "Free disk space is ${avail_gb} GiB (meets 48 GiB official minimum; 60+ GiB recommended)."
    else
        log_pass "Free disk space: ${avail_gb} GiB"
    fi
fi

# Build curated env array (passed via `env` — no eval)
run_env=("WINEPREFIX=$PREFIX_DIR")
if has_ja_jp_locale; then
    run_env+=("LANG=ja_JP.UTF-8" "LC_ALL=ja_JP.UTF-8")
    log_pass "Using Japanese locale: ja_JP.UTF-8"
else
    log_warn "ja_JP.UTF-8 locale is not generated on host; installer Japanese text may show '????'."
    log_warn "To fix on Arch/CachyOS: uncomment 'ja_JP.UTF-8 UTF-8' in /etc/locale.gen and run 'sudo locale-gen'."
fi

if [[ -n "$DXVK_DEVICE" ]]; then
    run_env+=("DXVK_FILTER_DEVICE_NAME=$DXVK_DEVICE")
    log_info "Setting DXVK_FILTER_DEVICE_NAME=$DXVK_DEVICE"
fi
if [[ -n "$DRI_PRIME_VAL" ]]; then
    run_env+=("DRI_PRIME=$DRI_PRIME_VAL")
    log_info "Setting DRI_PRIME=$DRI_PRIME_VAL"
fi

if [[ "$BACKEND" == "umu" ]]; then
    run_env+=(
        "PROTONPATH=$PROTON_PATH"
        "GAMEID=umu-default"
        "PROTON_USE_WOW64=1"
        "PROTON_VERB=waitforexitandrun"
    )
    log_info "Backend: umu-run | Proton: $PROTON_PATH | Prefix: $PREFIX_DIR"
else
    wow64_mode="$(detect_wine_wow64_mode)"
    wine_arch="$(wine_recommended_arch "$wow64_mode")"
    run_env+=("WINEARCH=$wine_arch")
    log_info "Backend: wine ($wow64_mode) | WINEARCH=$wine_arch | Prefix: $PREFIX_DIR"
fi

run_in_prefix() {
    local exe="$1"
    shift || true
    local cmd=()
    if [[ "$USE_GAMESCOPE" -eq 1 ]]; then
        cmd+=(gamescope -W 1280 -H 800 --)
    fi
    if [[ "$BACKEND" == "umu" ]]; then
        cmd+=(umu-run "$exe" "$@")
    else
        cmd+=(wine "$exe" "$@")
    fi
    env "${run_env[@]}" "${cmd[@]}"
}

# Initialize prefix if fresh
if [[ ! -f "$PREFIX_DIR/system.reg" && ! -f "$PREFIX_DIR/pfx/system.reg" ]]; then
    log_info "Initializing fresh prefix..."
    if [[ "$BACKEND" == "wine" ]]; then
        env "${run_env[@]}" wineboot --init
    else
        log_info "UMU will initialize the prefix on first executable launch."
    fi
fi

# Optional Japanese font install (recommended for plain Wine to avoid DQXConfig overlap)
if [[ "$INSTALL_FONTS" -eq 1 ]]; then
    if command -v winetricks >/dev/null 2>&1; then
        log_info "Installing Japanese font metrics (fakejapanese_ipamona) via winetricks..."
        if [[ "$BACKEND" == "umu" ]]; then
            env "${run_env[@]}" winetricks -q fakejapanese_ipamona || log_warn "winetricks font install returned non-zero; continuing."
        else
            env "${run_env[@]}" winetricks -q fakejapanese_ipamona || log_warn "winetricks font install returned non-zero; continuing."
        fi
    else
        log_warn "winetricks not found; skipping fakejapanese_ipamona."
    fi
fi

# Mode A: User-supplied expansion installer inside existing prefix
if [[ -n "$EXPANSION_EXE" ]]; then
    [[ -f "$EXPANSION_EXE" ]] || { log_err "Expansion installer not found: $EXPANSION_EXE"; exit 1; }
    EXPANSION_EXE="$(realpath "$EXPANSION_EXE")"
    drive_c="$(resolve_prefix_drive_c "$PREFIX_DIR")"
    if [[ ! -f "$drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X/Boot/DQXBoot.exe" ]]; then
        log_err "Base DQX install not found in prefix ($drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X/Boot/DQXBoot.exe)."
        log_err "Install the base game/trial into this prefix first."
        exit 1
    fi
    log_info "Launching expansion installer inside existing prefix (keep default install directory!): $EXPANSION_EXE"
    (
        cd "$(dirname "$EXPANSION_EXE")"
        run_in_prefix "$EXPANSION_EXE"
    )
    log_pass "Expansion installer exited. Note: if bulk install fails over the trial, run individual DQXVerNInstaller.exe files instead."
    exit 0
fi

# Mode B: Official Free Trial installer
cache_zip="$DQX_POC_ROOT/cache/DQXInstaller_ft.zip"
if [[ -n "$INSTALLER_ZIP" ]]; then
    [[ -f "$INSTALLER_ZIP" ]] || { log_err "Specified --installer-zip not found: $INSTALLER_ZIP"; exit 1; }
    cache_zip="$(realpath "$INSTALLER_ZIP")"
    log_info "Using local trial ZIP: $cache_zip"
elif [[ "$SKIP_DOWNLOAD" -eq 1 && -f "$cache_zip" ]]; then
    log_info "Reusing cached trial ZIP: $cache_zip"
else
    part_zip="${cache_zip}.part"
    log_info "Downloading official DQX Free Trial installer (~2.98 GB) from Square Enix..."
    curl --fail --location --continue-at - --output "$part_zip" "$DQX_TRIAL_URL"
    mv -f "$part_zip" "$cache_zip"
fi

actual_bytes="$(stat -c '%s' "$cache_zip")"
log_info "Trial ZIP size: $actual_bytes bytes"
if [[ "$actual_bytes" -ne "$DQX_TRIAL_EXPECTED_BYTES" ]]; then
    log_warn "Size differs from December 2026 observed size ($DQX_TRIAL_EXPECTED_BYTES bytes); Square Enix may have updated the installer."
fi

log_info "Verifying ZIP integrity (unzip -tq)..."
unzip -tq "$cache_zip"
observed_sha="$(sha256sum "$cache_zip" | awk '{print $1}')"
log_info "Observed SHA-256 (no Square Enix published checksum available): $observed_sha"

extract_dir="$DQX_POC_ROOT/cache/DQX_Trial_Installer"
if [[ ! -f "$extract_dir/DQXInstaller_ft.exe" ]]; then
    tmp_extract="$DQX_POC_ROOT/cache/.extract-$$"
    rm -rf "$tmp_extract"
    mkdir -p "$tmp_extract"
    log_info "Extracting DQXInstaller_ft.zip..."
    unzip -q "$cache_zip" -d "$tmp_extract"
    if [[ -f "$tmp_extract/DQX_Trial_Installer/DQXInstaller_ft.exe" ]]; then
        rm -rf "$extract_dir"
        mv "$tmp_extract/DQX_Trial_Installer" "$extract_dir"
        rmdir "$tmp_extract" 2>/dev/null || true
    elif [[ -f "$tmp_extract/DQXInstaller_ft.exe" ]]; then
        rm -rf "$extract_dir"
        mv "$tmp_extract" "$extract_dir"
    else
        rm -rf "$tmp_extract"
        log_err "Unexpected archive structure: DQXInstaller_ft.exe not found."
        exit 1
    fi
fi

installer_exe="$extract_dir/DQXInstaller_ft.exe"
log_info "Launching official interactive trial installer."
log_info "Keep the default installation path: C:\\Program Files (x86)\\SquareEnix\\DRAGON QUEST X"
(
    cd "$extract_dir"
    run_in_prefix "$installer_exe"
)

drive_c="$(resolve_prefix_drive_c "$PREFIX_DIR")"
boot_exe="$drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X/Boot/DQXBoot.exe"
game_exe="$drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X/Game/DQXGame.exe"

if [[ -f "$boot_exe" && -f "$game_exe" ]]; then
    log_pass "Base DQX installation detected!"
    log_info "Next step (Stage S3 patching & S4 gameplay):"
    if [[ "$BACKEND" == "umu" ]]; then
        printf '  %s --backend umu --proton %q --prefix %q\n' "$SCRIPT_DIR/run_dqx.sh" "$PROTON_PATH" "$PREFIX_DIR"
    else
        printf '  %s --backend wine --prefix %q\n' "$SCRIPT_DIR/run_dqx.sh" "$PREFIX_DIR"
    fi
else
    log_warn "Installer exited, but expected files were not both found:"
    log_warn "  Boot: $boot_exe"
    log_warn "  Game: $game_exe"
    exit 1
fi
