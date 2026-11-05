# Windows 7 runtime validation

Run from the repository root:

```sh
git submodule update --init --reference /home/sal/dev/Voyager7/vendor/ghostty vendor/ghostty
nix develop -c tests/win7/run-vm.sh       # 60 seconds of handshake stress per architecture
nix develop -c tests/win7/run-vm.sh 300   # longer run
nix develop -c env WIN7_REUSE_BUILD=1 tests/win7/run-vm.sh # verify hashes, rerun without rebuilding
```

The runner prepares the patched Ghostty tree, cross-compiles its complete C API
unit-test executable in ReleaseSafe and the runtime probe in ReleaseSafe for both Win7
GNU targets, and checks every executable with `check-win7-imports.py` before
uploading anything. `test-lib-vt-build -Demit-test-exe -Demit-lib-vt` installs
the C API closure; the separate `test-lib-vt-zig-build` step added by
`patches/ghostty/0002-*` installs the Zig API closure. Both run, matching the
test set counted by `zig build test-lib-vt` (including overlapping tests).
The build-only patch also keeps Ghostty's slow safety checks enabled when
emitting optimized tests: an upstream full-reset test requires that helper.
Final suite artifacts use ReleaseSafe with those checks; the historical Linux
baseline uses Debug.

The stock Zig 0.17 runner independently imports Win8 thread-alert APIs through
`std.Io.Threaded`. `prepare-suite.py` constructs a disposable symlink view of
the patched Nix Zig library and replaces only the two thread-alert declarations
with `thread-alert-shim.zig`. It also maps the newer precise realtime clock
to Win7 FILETIME and treats the newer prefetch request as an optional hint.
Auto-reset Win7 events keyed by thread ID retain
an unpark token until consumed. Handles and slots live until process exit
(maximum 32,768 distinct TIDs). This is test infrastructure, **not a production
backport**: no resources are reclaimed on thread exit. The runner, test bodies,
assertions and `std.testing.io` remain upstream. The existing patched address
wait queue is unchanged; the independent runtime probe uses the original Nix
library without this shim.

After the static import check, a tiny export probe queries every imported
symbol on the VM before any test executable is launched. This catches gaps in
the static denylist without asking the loader to start an incompatible test.

Voyager7 is x64-only (decided 2026-11-05). The 2026-11-05 run also covered x86;
its results and the removed x86 helpers are in `REPORT.md` and git history.
The two suite processes run together; memory-pressure probes run alone.

Only `C:\v7work\runtime` is used. The runner supplies Ghostty's snapshot
fixture text files at their original relative paths; expectEqual reads that
metadata at runtime even though fixture bytes are embedded in the executable. QEMU guest-agent errors stop execution; the
runner does not restart or reconfigure anything. Guest output is redirected to
files and pulled into `build/win7/results`; the build/run transcript is visible
on stdout. A nonzero suite exit is recorded and the other tests still run.

`runtime.zig` is an executable, not a Zig test: Ghostty's `builtin.is_test`
reset simulation is bypassed. A generated module inside `build/ghostty-src/src`
imports the actual patched `terminal/mem.zig` and `lib/TinyIo.zig` implementations.
The probe checks:

Diagnostic printing uses TinyIo plus test-only stderr writing/locking; stack
symbolization is disabled because Zig's Windows debug-info file-open retry
path independently references Win8 thread parking. None of these diagnostic
adapters changes the wait/wake functions being measured.


- 24 waiters, exactly 24 wake-single calls or one wake-all, for all four widths;
  each call must release the expected number. The shared value stays unchanged.
  A 500 ms settling period follows the ready counter (there is no public API
  for observing enqueue). Failure to settle fails the test rather than retrying
  and hiding a lost wake.
- The actual TinyIo Windows wrapper also gets zero-limit wake calls while
  waiters are queued and a one-nanosecond timeout to exercise sub-100ns rounding.
- Changed-value returns, including a high-word-only u64 mismatch;
  relative and absolute 5/250 ms deadlines for each width. Elapsed bounds allow
  20 ms early clock quantization and 400 ms late scheduler slop.
- 32 producer/consumer pairs choosing among 512 address words from seeded
  pseudorandom per-pair pools, with random
  delays, timeout/wake races, and single/all wakes. All four compare widths run concurrently, including split-word stores racing
  8-byte compares. A release toggle and acknowledgment prevent ABA on
  the small widths. Each publication must be
  acknowledged exactly once and in order. Some acknowledgement waits are
  infinite so timeout retries cannot mask lost wakes. Timed waits repeatedly
  create and remove stack waiters while their peers signal them.
- 16 threads passing a turn under the real std.Io mutex and condition with
  Ghostty TinyIo, 2,000 rounds each. This directly exercises the TinyIo Windows
  futex wrapper as well as the patched std queue. Zig 0.17 has moved these
  primitives out of std.Thread and into std.Io.
- A watchdog exits the process if progress stalls for 20 seconds, including
  while joining stuck threads. It is a runtime liveness check, not a memory
  sanitizer; passing cannot prove absence of every possible stack lifetime bug.
- 1,600 ranges, both reset modes, page counts 1/2/3/15/16/17/
  64/255 and page offsets 0..16. These include addresses not aligned to 64 KiB
  allocation granularity. Every zero byte is checked, strict-mode bytes are
  read and rewritten, and adjacent sentinel bytes must remain unchanged.
  These are ordinary 4 KiB pages and varying range sizes, not Windows large
  pages. A background thread touches and retains pressure allocations until
  the memory probe completes. The probe requests 65% of freshly measured free RAM. Actual
  allocation is printed, and pressure blocks are released before exit.

## Optional recommit OOM race (x64 only)

```sh
nix develop -c tests/win7/run-oom.sh
# Or build and run separately:
nix develop -c tests/win7/build.sh --oom-only
nix develop -c python3 tests/win7/run-vm.py --oom
```

This builds only `oom-recommit.exe` and its `oom-launcher.exe`, without building
Ghostty's test suites or the runtime probe. The child imports the real patched
`terminal/mem.zig` through `win7_probe.zig`, with `builtin.is_test == false`.
The Ghostty pin and production patches are unchanged.

The launcher sets `SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX`, creates the
child suspended, assigns it to a Job Object with a **64 MiB per-process commit
limit**, then resumes it. Kill-on-job-close cleans up the child even if the
launcher exits early. Only the child is in the job. No pagefile, physical-memory
limit, VM setting, or other process is changed.

The child creates its helper thread and reservations before filling the quota.
It first verifies a `MEM_COMMIT` into a separate reserved range fails at the
quota, succeeds after one filler page is decommitted, and restores the full
quota. The helper then repeatedly commits 4 KiB blocks in its own reservation,
while the main thread loops over the actual `.zero` decommit/recommit of a
4 MiB range. Every attempt is logged **before** calling `decommit`. The test
is a real allocation race, with no API interception or injected return values;
scheduling affects the iteration count. It fails if 100,000 attempts complete.
The parent independently enforces a 30-second deadline.

After a successful call the child checks every byte for zero. On recommit
failure the library panics before returning, so the test never reads that
uncommitted range. The executable uses Zig's default panic/abort implementation,
with stack tracing disabled and the existing TinyIo diagnostic stderr adapter;
it does not substitute a successful test exit for the panic. The launcher
requires exit **3**, the exact recommit panic message, a successful quota
preflight, and at least one attempt. A timeout, access violation, unexpected
exit, or explicit failure fails the launcher.

`run-oom.py` checks imports on both executables at the execution boundary. It
waits for `runtime.exe`, `ghostty-vt-test.exe`, and `ghostty-vt-c-test.exe` (and
other OOM probes) to disappear from `tasklist`, checking every 60 seconds. It
checks again immediately before launch and stops if the VM has become busy.
Guest-agent errors stop the run without restarting it. All guest paths are
under `C:\v7work\oom`; raw stderr, the runner transcript, binary hashes and
before/after task lists are saved under `build/win7/oom/results/`.

See [REPORT.md](REPORT.md) for the observed result and production-policy assessment.
