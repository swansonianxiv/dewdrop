#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd -- "$(dirname -- "$0")"
bin=${PIPE_HARNESS_BIN:-../../../target/win_pipe_harness}
backend=${1:-wine}
verb=${2:-runinprefix}
gameid=${3:-umu-default}
enter=${4:-0}
case "$verb" in waitforexitandrun|run|runinprefix) ;; *) exit 2 ;; esac
[[ $gameid == umu-default || $gameid =~ ^[0-9]+$ ]] && [[ $enter == 0 || $enter == 1 ]] || exit 2
unset UMU_CONTAINER_NSENTER WINEARCH STEAM_COMPAT_DATA_PATH
export WINEDEBUG=-all
case "$backend" in
    wine)
        runner=(wine)
        export WINEARCH=${PIPE_WINEARCH:-win64}
        export WINEDLLOVERRIDES=${WINEDLLOVERRIDES:-mscoree,mshtml=}
        ;;
    umu)
        : "${PROTONPATH:?Set PROTONPATH to the Proton directory}"
        runner=(umu-run)
        export PROTON_USE_WOW64=1 GAMEID="$gameid" UMU_RUNTIME_UPDATE=0
        ;;
    *) exit 2 ;;
esac
# Use a unique directory visible inside pressure-vessel, never a caller's prefix.
work=$(mktemp -d "$HOME/.dewdrop-pipe.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export WINEPREFIX="$work/prefix"
mkdir "$WINEPREFIX"
cp -- "$bin/pipe_server.exe" "$bin/pipe_client.exe" "$work/"
cd "$work"
PROTON_VERB=waitforexitandrun timeout -k 5 120 "${runner[@]}" "$work/pipe_server.exe" >server.log 2>&1 &
server=$!
for ((i=0; i<900; i++)); do
    [[ -f pipe_server.exe.ready ]] && break
    kill -0 "$server" 2>/dev/null || break
    sleep 0.1
done
client_result=1
touch client.log
if [[ -f pipe_server.exe.ready ]]; then
    if [[ $backend == umu && $enter == 1 ]]; then export UMU_CONTAINER_NSENTER=1; fi
    client_result=0
    PROTON_VERB="$verb" timeout -k 5 45 "${runner[@]}" "$work/pipe_client.exe" >client.log 2>&1 || client_result=$?
fi
server_result=0
wait "$server" || server_result=$?
wineserver_result=0
if [[ $backend == wine ]]; then
    timeout 15 wineserver -w || {
        wineserver_result=$?
        wineserver -k || true
    }
fi
if ((server_result || client_result || wineserver_result)) || [[ ! -f pipe_server.exe.ok || ! -f pipe_client.exe.ok ]]; then
    echo "FAIL server=$server_result client=$client_result wineserver=$wineserver_result" >&2
    tail -n 20 server.log client.log >&2
    exit 1
fi
echo "PASS $backend pipe and HKCU token matched"
