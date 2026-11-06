#!/usr/bin/env bash
# Run inside nix develop, after scripts/build-vt.sh.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$root/build/no-crt
mkdir -p "$out"
zig cc -target x86_64-windows.win7-gnu -O2 -nostdlib \
  -I"$root/vendor/ghostty/include" "$root/tests/no-crt/smoke.c" \
  "$root/build/out/x86_64-windows.win7-gnu/lib/ghostty-vt-static.lib" \
  -lkernel32 -lntdll -Wl,-e,mainCRTStartup -o "$out/vt-no-crt.exe"
python3 "$root/scripts/check-win7-imports.py" "$out/vt-no-crt.exe"
