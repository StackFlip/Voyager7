#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
for arch in x64 x86; do
    target=x86_64-windows.win7-gnu
    [[ $arch == x86 ]] && target=x86-windows.win7-gnu
    out="$root/build/win7/$arch"
    python3 tests/win7/make-import-list.py "$out/imports.zig" "$out/bin/ghostty-vt-test.exe" "$out/bin/ghostty-vt-c-test.exe" "$out/bin/runtime.exe"
    zig build-exe -O ReleaseSmall -fstrip -target "$target" --dep imports -Mroot=tests/win7/import-probe.zig -Mimports="$out/imports.zig" -femit-bin="$out/bin/import-probe.exe"
done
