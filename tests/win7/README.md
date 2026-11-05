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
library without this shim. The test-only x86 patch `0003-*` skips a 16 GiB
layout assertion that cannot fit in 32-bit usize and scales the hyperlink test
fixture to the architecture-dependent hint size.

After the static import check, a tiny export probe queries every imported
symbol on the VM before any test executable is launched. This catches gaps in
the static denylist without asking the loader to start an incompatible test.

On x86, the stock test-server protocol supplies test metadata and executes
each compiled test by index. One named test, `Page.layout can take a maxed
capacity`, is skipped because its layout cannot fit in 32-bit usize (a limit
upstream explicitly documents). A test panic is recorded as a failure and the remaining tests run in a fresh
stock-runner process (up to eight crashes); no crash is changed into a skip.
Raw protocol requests, responses, names and diagnostics are retained; missing results, errors and leaks fail the run. This
keeps every remaining original test function and its standard test setup.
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
- Changed-value returns, including a high-word-only u64 mismatch on x86;
  relative and absolute 5/250 ms deadlines for each width. Elapsed bounds allow
  20 ms early clock quantization and 400 ms late scheduler slop.
- 32 producer/consumer pairs choosing among 512 address words from seeded
  pseudorandom per-pair pools, with random
  delays, timeout/wake races, and single/all wakes. All four compare widths run concurrently, including split-word stores racing
  8-byte compares on x86. A release toggle and acknowledgment prevent ABA on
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
- 1,600 ranges per architecture, both reset modes, page counts 1/2/3/15/16/17/
  64/255 and page offsets 0..16. These include addresses not aligned to 64 KiB
  allocation granularity. Every zero byte is checked, strict-mode bytes are
  read and rewritten, and adjacent sentinel bytes must remain unchanged.
  These are ordinary 4 KiB pages and varying range sizes, not Windows large
  pages. A background thread touches and retains pressure allocations until
  the memory probe completes. x64 requests 65% of freshly measured free RAM;
  x86 caps that at 1,200 MiB to leave process address space available. Actual
  allocation is printed, and pressure blocks are released before exit.

The zero-required path's recommit abort is not deliberately forced: it would
need another allocator to consume the released commit charge in the short
VirtualFree/VirtualAlloc interval at the system commit limit. Holding 65% of
free physical RAM does not exhaust commit, especially with a pagefile. An OOM
race or an injected VirtualAlloc failure would test that panic; the runner
neither changes pagefile settings nor exhausts the shared VM's system commit.
