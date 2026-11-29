#!/usr/bin/env bash
# Build shared and static libghostty-vt for the Win7 targets from vendor/ghostty with patches/ghostty applied,
# then run the Win7 import check. Run inside `nix develop`.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
src=$root/build/ghostty-src
"$root/scripts/prepare-ghostty-src.sh"
targets=${TARGETS:-"x86_64-windows.win7-gnu"}
for t in $targets; do
  echo "=== $t"
  (cd "$src" && zig build -Demit-lib-vt=true -Doptimize=${OPTIMIZE:-ReleaseFast} -Dvoyager7-kitty-graphics=${KITTY_GRAPHICS:-false} -Dtarget="$t" --prefix "$root/build/out/$t")
  case "$t" in
    *-windows*) test -s "$root/build/out/$t/lib/ghostty-vt-static.lib" ;;
  esac
  # `voyager7 +version` reports the Zig that built this library (v7-vt build.rs).
  zig version > "$root/build/out/$t/zig-version"
  case "$t" in
    *-windows*) python3 "$root/scripts/check-win7-imports.py" "$root/build/out/$t/bin/ghostty-vt.dll" ;;
  esac
done
