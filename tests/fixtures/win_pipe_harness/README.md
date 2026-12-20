# Win32 named pipe and registry probe

[CONFIRMED FROM SOURCE] These GPL-3.0-or-later fixtures use no game files.
The server stores a per-run DWORD under `HKCU\Software\DQXPenguinTest`
and sends it through `\\.\pipe\DQXPenguinTest`. The client checks the
registry value and echoes it. Both processes must exit successfully and
write completion markers. The driver creates and removes its own temporary
prefix under `$HOME` and ignores inherited `WINEPREFIX` values.

## Build from the repository root

[EXPERIMENTALLY VERIFIED] On CachyOS with Wine 11.23 and LLVM installed,
`winegcc -b x86_64-w64-mingw32` produced standalone x86-64 PE files.
Ordinary `winegcc -m64` produced a shell wrapper and a Winelib shared object.
[UNTESTED] For MinGW-w64, replace the compiler array below with
`compiler=(x86_64-w64-mingw32-gcc)`.

```bash
compiler=(winegcc -b x86_64-w64-mingw32)
mkdir -p target/win_pipe_harness
for name in pipe_server pipe_client; do
    "${compiler[@]}" -Wall -Werror "tests/fixtures/win_pipe_harness/$name.c" \
        -o "target/win_pipe_harness/$name.exe" -ladvapi32
done
file target/win_pipe_harness/*.exe
```

## Run from the repository root

[CONFIRMED FROM SOURCE] Use Bash and GNU coreutils. Set `PIPE_HARNESS_BIN`
to an absolute directory for binaries built elsewhere. Set `PIPE_WINEARCH=wow64`
for multilib Wine 11. UMU needs a local Proton directory and its Steam Runtime.

```bash
harness=tests/fixtures/win_pipe_harness/run_harness.sh
"$harness" wine
export PROTONPATH=/usr/share/steam/compatibilitytools.d/proton-cachyos-slr
"$harness" umu run umu-default 0
"$harness" umu runinprefix umu-default 0
"$harness" umu runinprefix umu-default 1
"$harness" umu runinprefix 123456 1
"$harness" umu waitforexitandrun umu-default 0
```

[EXPERIMENTALLY VERIFIED] Wine 11.23 and the first four UMU cases passed
on CachyOS with umu-launcher 1.4.3 and cachyos-11.0-20261204-slr.
The last argument requests `UMU_CONTAINER_NSENTER=1` for the client when
set to 1. A pass proves shared pipe and registry access. UMU can fall back
silently, so actual namespace entry remains [UNTESTED].
The final command is a negative control. The server hit its 30-second
deadline and the test exited nonzero (server 5, client 1).

[EXPERIMENTALLY VERIFIED] With the installed UMU 1.4.4 zipapp first on
`PATH` and `PROTONPATH` set to each managed build, `"$harness" umu runinprefix
umu-default 0` also passed on cachyos-11.0-20261204-slr and GE-Proton11-19.

[CONFIRMED FROM SOURCE] Run the ignored integration test after building the fixtures.

```bash
cargo test --locked -p dqxpenguin-core --test pipe_harness -- --ignored
PIPE_BACKEND=umu PROTONPATH=/usr/share/steam/compatibilitytools.d/proton-cachyos-slr \
    cargo test --locked -p dqxpenguin-core --test pipe_harness -- --ignored
```
