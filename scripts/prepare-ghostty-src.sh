#!/usr/bin/env bash
# Create build/ghostty-src: a copy of vendor/ghostty with patches/ghostty/*.patch applied.
# Everything that builds against Ghostty (the lib-vt build, the test harness) uses this tree,
# never the raw submodule, so the Win7 patches always apply.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
src=$root/build/ghostty-src
rm -rf "$src"; mkdir -p "$root/build"
cp -a "$root/vendor/ghostty/." "$src"; rm -rf "$src/.git" "$src/.zig-cache" "$src/zig-out"
for p in "$root"/patches/ghostty/*.patch; do
  [ -e "$p" ] || continue
  echo "applying $(basename "$p")"; patch -d "$src" -p1 --forward --quiet < "$p"
done
