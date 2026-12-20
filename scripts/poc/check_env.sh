#!/usr/bin/env bash
# T-001: Read-only host & runtime pre-flight diagnostic script for DQXPenguin M0a.
# Makes ZERO system or prefix mutations.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib_common.sh
source "$SCRIPT_DIR/lib_common.sh"

usage() {
    cat <<'EOF'
Usage: check_env.sh [options]

Read-only host and runtime diagnostic for Dragon Quest X Online on Linux (M0a).

Options:
  --redacted            Scrub current username and home directory path from output.
  --prefix-root <dir>   Override directory used for disk-space and runtime checks
                        (default: $HOME/.local/share/dqxpenguin-poc).
  -h, --help            Show this help message and exit.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --redacted)
            REDACT=1
            shift
            ;;
        --prefix-root)
            [[ $# -ge 2 ]] || { log_err "--prefix-root requires a path"; exit 2; }
            DQX_POC_ROOT="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            log_err "Unknown option: $1"
            usage >&2
            exit 2
            ;;
    esac
done

PASS_COUNT=0
WARN_COUNT=0
FAIL_COUNT=0

record_pass() { PASS_COUNT=$((PASS_COUNT + 1)); log_pass "$*"; }
record_warn() { WARN_COUNT=$((WARN_COUNT + 1)); log_warn "$*"; }
record_fail() { FAIL_COUNT=$((FAIL_COUNT + 1)); log_fail "$*"; }

printf '=== DQXPenguin M0a Pre-Flight Environment Check ===\n\n'

# 1. OS / Kernel / Architecture
distro="unknown"
if [[ -r /etc/os-release ]]; then
    # shellcheck disable=SC1091
    distro="$(. /etc/os-release && printf '%s' "${PRETTY_NAME:-${NAME:-unknown}}")"
fi
log_info "OS: $distro | Kernel: $(uname -r) | Arch: $(uname -m)"
if [[ "$(uname -m)" == "x86_64" ]]; then
    record_pass "Host architecture is x86_64"
else
    record_fail "Host architecture is $(uname -m) (DQX Windows client + Wine/Proton require x86_64)"
fi

# 2. GPUs & Vulkan
gpu_count=0
if command -v lspci >/dev/null 2>&1; then
    while IFS= read -r line; do
        [[ -n "$line" ]] || continue
        gpu_count=$((gpu_count + 1))
        log_info "GPU: $line"
    done < <(lspci | grep -iE 'vga|3d|display' || true)
else
    record_warn "lspci not found; unable to enumerate GPUs"
fi

if [[ "$gpu_count" -ge 2 ]]; then
    record_warn "Multiple GPUs detected ($gpu_count); pass --dxvk-device <substring> or --dri-prime 1 to pin the discrete GPU"
elif [[ "$gpu_count" -eq 1 ]]; then
    record_pass "Single GPU detected"
fi

if command -v vulkaninfo >/dev/null 2>&1; then
    vk_ver="$(vulkaninfo --summary 2>/dev/null | grep -m1 'Vulkan Instance Version' || true)"
    if [[ -n "$vk_ver" ]]; then
        record_pass "Vulkan available ($vk_ver)"
    else
        record_warn "vulkaninfo present but failed to query Vulkan summary"
    fi
else
    record_warn "vulkaninfo not installed (cannot verify Vulkan instance)"
fi

# 3. Disk space
avail_gb="$(check_disk_gb "$DQX_POC_ROOT")"
if [[ -z "$avail_gb" ]]; then
    record_warn "Unable to determine free disk space at $DQX_POC_ROOT"
elif [[ "$avail_gb" -ge 60 ]]; then
    record_pass "Free disk space at $DQX_POC_ROOT: ${avail_gb} GiB (>= 60 GiB recommended)"
elif [[ "$avail_gb" -ge 48 ]]; then
    record_warn "Free disk space at $DQX_POC_ROOT: ${avail_gb} GiB (meets 48 GiB official minimum, below 60 GiB recommended headroom)"
else
    record_fail "Free disk space at $DQX_POC_ROOT: ${avail_gb} GiB (< 48 GiB official requirement)"
fi

# 4. Wine & WoW64 mode
if command -v wine >/dev/null 2>&1; then
    wine_ver="$(wine --version 2>/dev/null || printf 'unknown')"
    wow64_mode="$(detect_wine_wow64_mode)"
    rec_arch="$(wine_recommended_arch "$wow64_mode")"
    log_info "Wine: $wine_ver | Layout: $wow64_mode | Recommended WINEARCH: $rec_arch"
    if [[ "$wow64_mode" == "pure-wow64" || "$wow64_mode" == "multilib-wow64" ]]; then
        record_pass "Wine new-WoW64 capable runtime detected ($wine_ver, $wow64_mode)"
    else
        record_warn "Wine layout could not be confirmed as WoW64 ($wow64_mode)"
    fi
    if [[ -d /usr/share/wine/gecko ]]; then
        record_pass "System wine-gecko found at /usr/share/wine/gecko"
    else
        record_warn "No system /usr/share/wine/gecko (plain Wine launcher news panels may appear blank; install wine-gecko or let Wine prompt)"
    fi
else
    record_warn "System wine not installed (UMU+Proton backend can still be used)"
fi

# 5. UMU Launcher & Steam Runtime 4
if command -v umu-run >/dev/null 2>&1; then
    umu_ver="$(umu-run --version 2>/dev/null | head -n 1 || printf 'unknown')"
    record_pass "umu-run available ($umu_ver)"
    if check_python_310_plus; then
        record_pass "Python 3.10+ available ($(python3 --version 2>&1))"
    else
        record_fail "Python 3.10+ required by umu-run is missing or too old"
    fi
    if [[ -d "$HOME/.local/share/umu/steamrt4" ]]; then
        record_pass "Steam Runtime 4 (steamrt4) cache present"
    else
        log_info "steamrt4 not yet cached under ~/.local/share/umu/steamrt4 (umu-run will download it on first launch)"
    fi
else
    record_warn "umu-run not installed (plain Wine backend can still be used)"
fi

# 6. Discovered Proton builds
proton_count=0
while IFS= read -r pdir; do
    [[ -n "$pdir" ]] || continue
    proton_count=$((proton_count + 1))
    pver="no version file"
    [[ -r "$pdir/version" ]] && pver="$(tr -d '\r\n' < "$pdir/version")"
    log_info "Proton: $pdir ($pver)"
done < <(discover_proton_dirs)

if [[ "$proton_count" -gt 0 ]]; then
    record_pass "Discovered $proton_count Proton compatibility tool(s)"
else
    record_warn "No Proton builds discovered in compatibilitytools.d"
fi

# Ensure at least one compatibility backend exists
if ! command -v wine >/dev/null 2>&1 && { ! command -v umu-run >/dev/null 2>&1 || [[ "$proton_count" -eq 0 ]]; }; then
    record_fail "No usable compatibility backend found (need either wine or umu-run + a Proton build)"
fi

# 7. Japanese UTF-8 locale
if has_ja_jp_locale; then
    record_pass "ja_JP.UTF-8 locale is generated on host"
else
    record_warn "ja_JP.UTF-8 locale is MISSING on host (installer/launcher Japanese text may render as '????'). Fix on Arch/CachyOS: uncomment 'ja_JP.UTF-8 UTF-8' in /etc/locale.gen and run 'sudo locale-gen'"
fi

# 8. Host GStreamer elements (relevant for plain Wine 11.x and Proton-CachyOS WMV3 playback)
if command -v gst-inspect-1.0 >/dev/null 2>&1; then
    gst_missing=()
    for elem in asfdemux avdec_wmv3 avdec_wmav2 videoconvert audioconvert audioresample; do
        if ! gst-inspect-1.0 "$elem" >/dev/null 2>&1; then
            gst_missing+=("$elem")
        fi
    done
    if [[ "${#gst_missing[@]}" -eq 0 ]]; then
        record_pass "All 6 host GStreamer WMV3/WMAv2 pipeline elements present"
    else
        record_warn "Missing host GStreamer element(s): ${gst_missing[*]} (needed for plain Wine WMV3 cutscenes)"
    fi
else
    record_warn "gst-inspect-1.0 not installed (cannot check plain Wine media pipeline)"
fi

# 9. Supporting CLI tools
missing_req=()
for tool in curl unzip flock; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        missing_req+=("$tool")
    fi
done
if [[ "${#missing_req[@]}" -eq 0 ]]; then
    record_pass "Required PoC tools present (curl, unzip, flock)"
else
    record_fail "Missing required PoC tool(s): ${missing_req[*]}"
fi

for opt_tool in winetricks gamescope flatpak; do
    if command -v "$opt_tool" >/dev/null 2>&1; then
        log_info "Optional tool present: $opt_tool"
    else
        log_info "Optional tool absent: $opt_tool"
    fi
done

# 10. Optional local Ollama probe (informational only; T-003 deferred)
if command -v curl >/dev/null 2>&1 && curl -fsS --max-time 2 "http://127.0.0.1:11434/api/tags" >/dev/null 2>&1; then
    log_info "Local Ollama reachable at http://127.0.0.1:11434 (optional; translation testing deferred)"
else
    log_info "Local Ollama not detected at http://127.0.0.1:11434 (optional; not required for M0a)"
fi

printf '\n=== Summary: %d PASS, %d WARN, %d FAIL ===\n' "$PASS_COUNT" "$WARN_COUNT" "$FAIL_COUNT"
if [[ "$FAIL_COUNT" -gt 0 ]]; then
    exit 1
fi
exit 0
