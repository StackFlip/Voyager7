#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
scripts/prepare-ghostty-src.sh
if [[ ${1:-} == --oom-only ]]; then
    mkdir -p build/win7/oom
    cp tests/win7/test_io.zig build/ghostty-src/src/win7_test_io.zig
else
    python3 tests/win7/prepare-suite.py
fi
# This wrapper lives inside Ghostty's module root so relative imports reach the
# actual patched files. No copies of the Windows implementations are tested.
cat > build/ghostty-src/src/win7_probe.zig <<'ZIG'
pub const mem = @import("terminal/mem.zig");
pub const TinyIo = @import("lib/TinyIo.zig");
pub const futex = @import("lib/tinyio/windows.zig");
pub const debug_io = @import("win7_test_io.zig").io;
pub const panicFn = @import("win7_test_io.zig").panicFn;
ZIG
if [[ ${1:-} == --oom-only ]]; then
    zig build-exe -O ReleaseSafe -target x86_64-windows.win7-gnu --dep ghost -Mroot=tests/win7/oom-recommit.zig -Mghost=build/ghostty-src/src/win7_probe.zig -femit-bin=build/win7/oom/oom-recommit.exe
    zig_bin=$(readlink -f "$(command -v zig)")
    zig_lib=$(dirname "$(dirname "$zig_bin")")/lib
    zig cc -target x86_64-windows.win7-gnu -isystem "$zig_lib/libc/include/any-windows-any" -O2 -nostdlib -fno-builtin -Wl,--entry,mainCRTStartup tests/win7/oom-launcher.c -lkernel32 -o build/win7/oom/oom-launcher.exe
    for exe in build/win7/oom/*.exe; do python3 scripts/check-win7-imports.py "$exe"; done
    exit 0
fi
for arch in x64; do
    target=x86_64-windows.win7-gnu
    out="$root/build/win7/$arch"
    mkdir -p "$out/bin"
    (cd build/ghostty-src && ZIG_LIB_DIR="$root/build/win7/test-zig-lib" zig build --cache-dir "$root/build/win7/cache" test-lib-vt-build -Demit-test-exe -Demit-lib-vt -Doptimize=ReleaseSafe -Dtarget="$target" --prefix "$out" -j2)
    (cd build/ghostty-src && ZIG_LIB_DIR="$root/build/win7/test-zig-lib" zig build --cache-dir "$root/build/win7/cache" test-lib-vt-zig-build -Demit-test-exe -Demit-lib-vt -Doptimize=ReleaseSafe -Dtarget="$target" --prefix "$out" -j2)
    zig build-exe -O ReleaseSafe -target "$target" --dep ghost -Mroot=tests/win7/runtime.zig -Mghost=build/ghostty-src/src/win7_probe.zig -femit-bin="$out/bin/runtime.exe"
    for exe in "$out"/bin/*.exe; do python3 scripts/check-win7-imports.py "$exe"; done
done
