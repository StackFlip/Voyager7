# CRT-free libghostty-vt validation — 2026-11-06

All runtime acceptance checks passed. No commits, branches or vendor edits were made.

## Build and policy

- Patched Zig 0.17; target `x86_64-windows.win7-gnu`; ReleaseFast.
- Static library: `build/out/x86_64-windows.win7-gnu/lib/ghostty-vt-static.lib`, 10,984,750 bytes.
- Smoke executable: `build/no-crt/vt-no-crt.exe`, 2,204,160 bytes (unstripped).
- DLL: `build/out/x86_64-windows.win7-gnu/bin/ghostty-vt.dll`, 2,213,888 bytes.
- Strict import checker passes on both DLL and smoke executable.
- Saved old DLL (`build/t1/old-ghostty-vt.dll`) fails on six UCRT API sets, also with `--allow-msvcrt`.
- `python3 tests/test_check_win7_imports.py`: 3 tests pass; the two CRT-policy tests failed before implementation.
- Full objdump output: `build/t1/no-crt-imports.txt`; baseline: `build/t1/old-imports.txt`.

## Verification commands

```sh
# Preparation is performed by scripts/build-vt.sh / tests/harness/build.sh.
# Final library build, after applying patch 0003 to build/ghostty-src:
nix develop -c bash -c 'cd build/ghostty-src && zig build -Demit-lib-vt=true -Doptimize=ReleaseFast -Dtarget=x86_64-windows.win7-gnu --prefix "$PWD/../out/x86_64-windows.win7-gnu"'
nix develop -c bash tests/no-crt/build.sh
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast -Dtarget=x86_64-windows.win7-gnu --prefix "$PWD/../../build/harness/x86_64-windows.win7-gnu"'
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast --prefix "$PWD/../../build/harness/native"'
python3 tests/test_check_win7_imports.py
bash tests/run-corpus.sh
python3 scripts/check-win7-imports.py build/no-crt/vt-no-crt.exe
python3 scripts/check-win7-imports.py --allow-msvcrt build/harness/x86_64-windows.win7-gnu/bin/vt_harness.exe
bash scripts/package-win7-test.sh
```

All commands above passed on the final implementation. The patch's reverse
`--dry-run` also passed against the prepared source, including the new header.

## Smoke executable imports

| DLL | Functions |
| --- | --- |
| KERNEL32.dll | ExitProcess, GetFinalPathNameByHandleW, VirtualAlloc |
| ntdll.dll | NtAllocateVirtualMemory, NtClose, NtCreateFile, NtDeviceIoControlFile, NtFreeVirtualMemory, NtOpenFile, NtQueryInformationFile, NtReadFile, NtSetInformationFile, NtWriteFile, RtlAcquireSRWLockExclusive, RtlEqualUnicodeString, RtlGetFullPathName_U, RtlReleaseSRWLockExclusive, RtlSleepConditionVariableSRW, RtlWakeConditionVariable |

No UCRT or msvcrt imports. The test creates a terminal, feeds VT bytes, reads
back `H` from the first cell, frees the terminal, and exits through ExitProcess.
The same checked executable exited 0 on both `win7` and `win10`, at
`C:\v7\t1\vt-no-crt.exe`, driven by `scripts/win7vm.py`.

## Corpus

- Native Linux: `bash tests/run-corpus.sh`: 46 cases, 0 failures.
- Win7: packaged by `scripts/package-win7-test.sh`, transferred using
  `scripts/win7vm.py push-dir build/voyager7-win7-test C:\v7\t1\corpus-test`,
  run with `scripts/win7vm.py exec C:\v7\t1\corpus-test\run-win7.bat`:
  x64: 46 passed, 0 failed.
- Win7 results: `build/t1/win7-corpus-results.txt`.
- Harness imports: msvcrt.dll, ntdll.dll, KERNEL32.dll. It passes with
  `--allow-msvcrt` and fails without that flag. No UCRT exception exists.
- The checkout actually contained 40 fixtures despite the brief's 46 baseline.
  Added six focused title, grapheme, page-churn and resize fixtures; their text
  goldens come from the pinned native Linux harness. No existing golden changed.

## Implementation decisions and limits

SIMD helpers force libc (including environment and memory helpers), and Wuffs
separately forced libc on Windows. Patch 0003 disables Windows SIMD by default
and reuses Wuffs' existing minimal-header/no-libc path. Clang's intrinsic headers
also need a minimal malloc.h containing declarations only. Compiler-rt already
bundles the required memory and math helpers.

The original SMP allocator also required `_tls_index` when linked into a plain
C entry point. Windows now defaults to Zig's VirtualAlloc-backed page allocator,
before considering libc. This avoids both CRT and host TLS startup requirements.
It trades allocation density for simplicity: small allocations reserve memory
at OS granularity. Custom GhosttyAllocator callbacks remain supported. Memory
footprint and throughput budgets were not measured.

The corpus harness alone uses the in-box msvcrt with an explicit import library,
legacy header selection, standard-stream access and its own startup stub. Its
compatibility helpers never enter libghostty-vt. It requires llvm-dlltool, now
present in the shared development shell.

No Rust integration, upstream Ghostty test-suite rerun, Win10 corpus run, or
performance benchmark was performed. No changes outside the owned files are
required. Parent may update docs/guides/test-results.md with these results.

Final SHA-256:

- Smoke exe: `03a0816dd6e5e24066046aac4cf36084d141a57968294d29a8e7aec08c092c6c`.
- Static library: `554914c37d927a83fac4bca6a12335d933d99ffd1960dbbe43363142d1fa6558`.

The final native rebuild again passed 46/46. Forward patch dry-run against the
vendored source and final whitespace/shell/Python syntax checks passed.
