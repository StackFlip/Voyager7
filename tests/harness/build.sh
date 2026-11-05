#!/usr/bin/env bash
# Run inside nix develop. Dependency builds leave the vendored source untouched.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
"$root/scripts/prepare-ghostty-src.sh"
cd "$root/tests/harness"
for target in native x86-linux-musl x86_64-windows.win7-gnu x86-windows.win7-gnu; do
    echo "Building $target"
    args=()
    if [[ $target != native ]]; then args+=("-Dtarget=$target"); fi
    zig build -Doptimize=ReleaseFast "${args[@]}" --prefix "$root/build/harness/$target"
done
for target in x86_64-windows.win7-gnu x86-windows.win7-gnu; do
    python3 "$root/scripts/check-win7-imports.py" "$root/build/harness/$target/bin/vt_harness.exe"
done
