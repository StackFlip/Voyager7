#!/usr/bin/env bash
# Build kgtool.exe (no CRT; kernel32, user32 and shell32 only). Run inside nix develop.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$root/build/kitty
mkdir -p "$out"
# mingw headers come with libc, so compile first and link without the CRT.
zig cc -target x86_64-windows-gnu -Os -fno-builtin -mno-stack-arg-probe \
  -c "$root/tests/kitty/kgtool.c" -o "$out/kgtool.o"
zig cc -target x86_64-windows-gnu -nostdlib "$out/kgtool.o" -lkernel32 -luser32 -lshell32 \
  -Wl,-e,mainCRTStartup -Wl,--subsystem,console -o "$out/kgtool.exe"
python3 "$root/scripts/check-win7-imports.py" "$out/kgtool.exe"
