"""Make a disposable test std-lib view; production Nix std remains untouched.

The default Zig test runner uses Io.Threaded, including Win8 thread-alert APIs
independently of RtlWaitOnAddress. Supply those two APIs for test infrastructure
only, with Win7 auto-reset events. The original patched Rtl functions are copied
unchanged. Keep the stock runner, std.testing.io, test bodies and assertions.
"""
import os
import pathlib
import re
import shutil
import subprocess
root = pathlib.Path(__file__).resolve().parents[2]
src = root / 'build/ghostty-src'
shutil.copyfile(root / 'tests/win7/test_io.zig', src / 'src/win7_test_io.zig')
lib = root / 'build/win7/test-zig-lib'
zig = pathlib.Path(shutil.which('zig')).resolve()
original_lib = zig.parent.parent / 'lib'
# Rebuild the view every run: it mirrors the patched Nix Zig lib, which changes whenever
# patches/zig changes. Reusing an old view would silently test stale std code. The copy
# keeps the store's read-only directory modes, so make it writable before deleting.
if lib.exists():
    subprocess.run(['chmod', '-R', 'u+w', str(lib)], check=True)
    shutil.rmtree(lib)
lib.parent.mkdir(parents=True, exist_ok=True)
subprocess.run(['cp', '-as', str(original_lib), str(lib)], check=True)
for name in ('std/testing.zig', 'std/os/windows/ntdll.zig'):
    target = lib / name
    os.chmod(target.parent, 0o755)
    if target.exists() or target.is_symlink(): target.unlink()
    original = (original_lib / name).read_text()
    if name.endswith('ntdll.zig'):
        pattern = r'pub extern "ntdll" fn NtWaitForAlertByThreadId\([\s\S]*?pub extern "ntdll" fn NtAlertThreadByThreadId\(ThreadId: DWORD\) callconv\(\.winapi\) NTSTATUS;'
        original, count = re.subn(pattern, lambda _: (root / 'tests/win7/thread-alert-shim.zig').read_text(), original)
        assert count == 1
        original, count = re.subn(r'pub extern "ntdll" fn RtlGetSystemTimePrecise\(\) callconv\(\.winapi\) LARGE_INTEGER;', '', original)
        assert count == 1
        original, count = re.subn(r'pub extern "ntdll" fn NtSetInformationVirtualMemory\([\s\S]*?\) callconv\(\.winapi\) NTSTATUS;', '', original)
        assert count == 1
    target.write_text(original)
