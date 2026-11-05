# Test results

## 2026-11-05: wait/wake stress and memory reset on Windows 7

**Runtime probes pass on x64 and x86; full-suite x86 failures are documented.**
Both architectures completed 60.063 seconds of mixed 1/2/4/8-byte waits across
512 address words with 64 threads, 32,000 mutex/condition turns with 16 threads,
and 1,600 memory ranges in both reset modes. The pressure thread obtained
3,273 MiB on x64 and 1,200 MiB on x86. No replacement-patch defect was found.

The complete Ghostty test step gives x64 **7,119 passed, 70 skipped, 0 failed**,
and x86 **7,091 passed, 74 skipped, 24 failed**, with zero tests left unrun and
zero leaks. The x86 failures are 22 native-layout expectations plus two instances
of an upstream malformed-snapshot capacity-validation overflow. This decoder
bug remains unfixed. The production Win7 patches are unchanged; the import
checker now rejects two additional missing APIs discovered by a safe export probe.

See [the full report](../tests/win7/REPORT.md),
[actual runner output](../tests/win7/results/runner.txt), and
[reproduction instructions](../tests/win7/README.md). Recommit failure under
forced commit exhaustion was not tested. The final suites use ReleaseSafe with
slow safety enabled; the earlier Linux baseline used Debug.

## 2026-11-04: libghostty-vt on Windows 7 (roadmap step 1)

**Result: pass.** All 27 corpus cases pass on Windows 7 for both x64 and x86. Each dump matches
the Linux golden byte for byte.

| | |
|---|---|
| Voyager7 commit | `60c5058` |
| Ghostty | `vendor/ghostty` at `c7f68a7` (upstream main, 2026-11-03) |
| Zig | 0.17.0 from `flake.nix`, with `patches/zig/0000-*` (Ghostty upstream) and `0001-win7-memory-and-futex.patch` |
| Ghostty patches | `patches/ghostty/0001-win7-memory-and-futex.patch` |
| Test machine | Windows 7 Ultimate SP1 (6.1.7601) x64, fully updated with the Universal CRT, running as a QEMU/KVM guest |
| Binaries | `vt_harness.exe` with libghostty-vt linked in statically, built for `x86_64-windows.win7-gnu` and `x86-windows.win7-gnu` (ReleaseFast) |

### What we did

1. **The unpatched build fails.** An unpatched build imports 4 functions that Windows 7 lacks:
   `ntdll!RtlWaitOnAddress`, `RtlWakeAddressAll` and `RtlWakeAddressSingle` (Windows 8+), and
   `kernel32!DiscardVirtualMemory` (Windows 8.1 Update+). Any missing import stops Windows from
   loading the DLL, so it can't load on Windows 7.
2. **Patched.** The wait/wake calls are replaced with SRW locks plus a condition variable per
   waiter, in both Ghostty and Zig's standard library. `DiscardVirtualMemory` is replaced with
   `VirtualAlloc(MEM_RESET)`, and with decommit then recommit where the memory must read back
   as zero.
3. **Import check.** `scripts/check-win7-imports.py` reports OK for both DLLs and both harness
   exes.
4. **Linux regression check.** With the patches applied, Ghostty's `zig build test-lib-vt`
   (Debug) gives 7,111 passed and 74 skipped. This doesn't exercise the Windows code paths.
5. **Windows 7 run.** `tests/run-win7.bat` gives `x64: 27 passed, 0 failed` and
   `x86: 27 passed, 0 failed`. Each case runs a one-shot feed and a seeded chunked feed, and
   both must match.
6. **The test catches failures.** Replacing one expected result with garbage made that case
   fail on both architectures, and the script exited nonzero.

### Not verified

- **Unpatched exe on Windows 7.** We ran it on the VM to confirm it fails to load. It returned
  no exit code, and the guest agent then stopped responding, so the result is inconclusive.
- **Wait/wake under contention, and memory reset under pressure.** These are queued in the
  README roadmap under step 1, "Next up".

### How to reproduce

```sh
nix develop -c bash tests/harness/build.sh       # builds the harness for native and Win7; runs the import check
nix develop -c bash tests/run-corpus.sh          # Linux goldens
nix develop -c bash scripts/package-win7-test.sh # build/voyager7-win7-test.zip
# Then on the Windows 7 machine: unzip it and run run-win7.bat.
