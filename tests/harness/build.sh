#!/usr/bin/env bash
# Run inside nix develop. Dependency builds leave the vendored source untouched.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root/tests/harness"
for target in native x86_64-windows.win7-gnu x86-windows.win7-gnu; do
    echo "Building $target"
    args=()
    if [[ $target != native ]]; then args+=("-Dtarget=$target"); fi
    zig build -Doptimize=ReleaseFast "${args[@]}" --prefix "$root/build/harness/$target"
done
