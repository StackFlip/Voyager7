#!/usr/bin/env bash
# Build libghostty-vt for the Win7 targets from vendor/ghostty with patches/ghostty applied,
# then run the Win7 import check. Run inside `nix develop`.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
src=$root/build/ghostty-src
rm -rf "$src"; mkdir -p "$root/build"
git -C "$root/vendor/ghostty" worktree prune
cp -a "$root/vendor/ghostty/." "$src"; rm -rf "$src/.git"
for p in "$root"/patches/ghostty/*.patch; do
  [ -e "$p" ] || continue
  echo "applying $(basename "$p")"; patch -d "$src" -p1 --forward < "$p"
done
targets=${TARGETS:-"x86_64-windows.win7-gnu x86-windows.win7-gnu"}
for t in $targets; do
  echo "=== $t"
  (cd "$src" && zig build -Demit-lib-vt=true -Doptimize=${OPTIMIZE:-ReleaseFast} -Dtarget="$t" --prefix "$root/build/out/$t")
  python3 "$root/scripts/check-win7-imports.py" "$root/build/out/$t/bin/ghostty-vt.dll"
done
