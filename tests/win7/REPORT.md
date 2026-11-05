# Windows 7 runtime validation — 2026-11-05

> **Note (2026-11-05, later):** Voyager7 is now x64-only. The x86 results below are kept as
> a historical record. The x86-only helpers (`zig_protocol.py`, `audit-goldens.py`, and
> `patches/ghostty/0003-*`) were removed; they are in git history at `eb1d291`.

**The wait/wake and memory-reset probes pass on x64 and x86.** No defect was
found in the existing Win7 replacement patches, and neither patch was changed.
The full Ghostty suite passes on x64. On x86 it exposes architecture-dependent
test expectations and a real upstream malformed-snapshot validation overflow.
All failures were investigated; no tests remain unrun after a panic.

Base: Voyager7 `944f45a`; Ghostty remains at
`c7f68a7f48c6a5b357689eb8c2328bc2dab5d8ed`. Toolchain: the repository's patched
Zig 0.17.0 in `nix develop`. Guest: Windows 7 Ultimate SP1 x64, 6.1.7601,
6,290,928 KiB visible RAM, four logical CPUs. Commands ran as SYSTEM through
`scripts/win7vm.py`. Guest files and working directories stayed beneath
`C:\v7work\runtime`; no reboot or reconfiguration was performed. The guest
agent remained responsive throughout.

## Full lib-vt suite

Both executables that contribute to `zig build test-lib-vt` were compiled and
run. Their overlapping test closures are counted separately, matching the
historical Linux build-step total.

| Platform / executable | Passed | Skipped | Failed |
|---|---:|---:|---:|
| Linux historical combined baseline, Debug | 7,111 | 74 | 0 |
| Win7 x64 Zig API | 3,316 | 35 | 0 |
| Win7 x64 C API | 3,803 | 35 | 0 |
| **Win7 x64 combined** | **7,119** | **70** | **0** |
| Win7 x86 Zig API | 3,302 | 37 | 12 |
| Win7 x86 C API | 3,789 | 37 | 12 |
| **Win7 x86 combined** | **7,091** | **74** | **24** |

Windows contributes two additional TinyIo test functions per executable
(path conversion and symlink realPath), accounting for four extra test
instances. The historical Linux skip-name manifest was not preserved; the
remaining skip-count difference is not attributed to individual Linux cases.
Platform/feature skips are visible in the full logs.

Final suite artifacts use **ReleaseSafe with Ghostty's slow runtime safety
checks enabled**, preserving the safety setting used by Debug. An upstream
full-reset test calls a helper that requires this setting. Debug was initially
used, but its VM execution was much slower. Final suite durations were 153.435 s
and 134.445 s for x64 Zig/C, and 210.441 s and 239.789 s for x86 Zig/C. The two
suite processes ran together; memory-pressure probes ran alone. There were
**zero leaks and zero unrun tests** in the final traversal.

### Every x86 failure

Each of these 12 cases appears in both executables, giving 24 failed test
instances. See [the complete failure list](results/x86-failures.txt) and
[full compressed logs](results/).

1. **One page-count expectation per executable.**
   `PageList grow carry-over respects byte limit` expects five pages but gets
   six. The preceding assertion that the byte budget is respected **passes**.
   Native table/layout sizes differ on x86, so a fixed pruning/page-count
   expectation is inappropriate across architectures. The later pool-free-count
   assertion is not reached after this failure. This is an architecture-dependent
   test expectation, not evidence of broken memory reclamation.
2. **Ten native-capacity golden expectations per executable.** The complete
   snapshot plus nine Kitty snapshot fixtures differ. The default hyperlink
   capacity is derived from `@sizeOf(hyperlink.Set.Item)` in `terminal/page.zig`;
   `snapshot/page.zig` serializes that native capacity hint. On x86 the relevant
   hint is 112 bytes instead of the fixture's 192 bytes. An independent byte
   audit of all ten candidates proves that **only PAGE capacity hints and their
   CRC32C fields differ**; every candidate PAGE checksum is valid, and all other
   payload bytes match. This is not a path or line-ending mismatch. See the
   [audit and candidates](results/x86-golden-candidates/audit.json).
   The byte comparison fails before subsequent assertions within those fixture
   tests; those later assertions are not claimed as verified by these failures.
3. **One real decoder bug per executable.**
   `decode rejects capacity exceeding maximum page size` panics with integer
   overflow. `Header.pageCapacity` calls `TerminalPage.layout(cap)` **before**
   checking the resulting size against `max_page_size`. Extreme untrusted
   capacities overflow 32-bit layout arithmetic before the decoder can return
   `error.PageTooLarge`. This is upstream x86 validation behavior, independent
   of the Win7 memory/futex patches. It remains unfixed here. The stock test
   process exits 3; the driver records a failed test and starts a fresh process
   to run the remaining requests. A fix needs checked/wider size validation
   before calling the unchecked native layout routine.

Two 64-bit-only layout cases are explicitly skipped on x86: the hash-map test
requiring a 16 GiB `usize` (a compile-time test-portability guard), and
`Page.layout can take a maxed capacity` (an exact-name driver exclusion).
Upstream's `Capacity` documentation explicitly acknowledges that a maximum
layout can overflow the 32-bit address space. These account for four additional
skipped instances across the two executables. The malformed-input decoder
case above is **not skipped**: it is executed and counted as a failure.

No production fixes were made for these upstream x86 issues. The existing Win7
replacement patches were not implicated by any failure.

## Wait/wake stress

| Final probe | x64 | x86 |
|---|---:|---:|
| Random stress elapsed | 60.063 s | 60.063 s |
| Checked publish/acknowledgment handshakes | 2,979,259 | 4,910,121 |
| Threads / address words | 64 / 512 | 64 / 512 |
| Mutex/condition turns, 16 threads | 32,000 | 32,000 |
| Mutex/condition elapsed | 453 ms | 437 ms |
| Overall probe command duration | 71.647 s | 70.574 s |

The final probe uses all four compare widths concurrently. Producer/consumer
pairs choose from pseudorandom per-pair address pools; release toggles and
acknowledgments prevent ABA even for the byte-sized waits. Two separate u32
stores race the eight-byte comparison, including on x86. Every publication
must be consumed once and in order. Random timeout/wake races repeatedly retire
stack waiters; some acknowledgment waits are infinite so timeout retries cannot
hide lost wakeups. A watchdog exits if progress stops for 20 seconds, including
while joining stuck threads. No hang, invariant failure, or crash occurred.

For **each** width, 24 waiters were released by exactly 24 wake-single calls,
and a separate group by one wake-all. Changed-value calls returned immediately,
including an x86 u64 high-word-only mismatch. All 16 timeout checks per target
returned `TIMEOUT`: 5 ms relative/absolute waits measured 15–16 ms and 250 ms
waits measured 250 ms. Bounds allow timer quantization/scheduler slop while
rejecting errors on the scale of the requested hundreds of milliseconds.

Ghostty's actual TinyIo Windows wrapper was exercised directly for wake-zero
and sub-100ns timeouts, and through the real `std.Io.Mutex`/`Condition` for the
16-thread turn-taking test. Zig 0.17 moved these primitives from std.Thread to
std.Io. The standalone probe uses the **original patched Nix standard library**,
not the extra suite-support implementation described below.

## Memory reset under pressure

| Final probe | x64 | x86 |
|---|---:|---:|
| Background allocation requested and obtained | 3,273 MiB | 1,200 MiB |
| Ranges tested | 1,600 | 1,600 |
| Reset operations, both modes | 3,200 | 3,200 |
| Memory phase elapsed | 828 ms | 704 ms |

WMIC was queried immediately before each probe. x64 requested 65% of free
physical memory, below the 70% limit. x86 was capped at 1,200 MiB to leave process
address space available. The background thread touched and retained every
allocated block until the range checks completed. See the recorded
[RAM measurements](results/x64-runtime-ram.txt),
[x86 measurement](results/x86-runtime-ram.txt), and raw runtime logs.

The executable imports the actual patched `terminal/mem.zig` with
`builtin.is_test == false`; it does not use Ghostty's test-mode zeroing simulation.
Each target completed 200 loops over page counts 1/2/3/15/16/17/64/255 and page
offsets 0..16 inside a 2 MiB reservation. These are ordinary 4 KiB pages and
include subranges not aligned to 64 KiB allocation granularity.

After MEM_RESET, every byte was read, then written and checked. After the
zero-required decommit/recommit path, every byte was checked for zero. Sentinel
bytes outside each range stayed unchanged; mappings remained writable after
recommit. Both modes succeeded throughout. x86 `canReclaim` deliberately reports
false as a policy, but direct `decommit` calls still execute these Windows paths.

**The recommit-failure panic was not forced and did not occur.** WMIC reported
12,579,956 KiB total virtual memory and 11,345,392 KiB free at a separate
measurement. Holding 65% of free physical RAM does not exhaust system commit.
A practical failure could occur if another allocator consumes the commit charge
released between decommit and recommit while system commit is exhausted, or
through another allocation resource failure. Fault injection would test the
panic deterministically. The shared VM's pagefile and commit limit were not changed.

## Runner, fixes, and evidence

Commands actually used:

```sh
git submodule update --init --reference /home/sal/dev/Voyager7/vendor/ghostty vendor/ghostty
nix develop -c tests/win7/run-vm.sh
nix develop -c env WIN7_REUSE_BUILD=1 tests/win7/run-vm.sh
```

The first complete run built all artifacts and exposed the x86 panic truncating
the suite. The final traversal used the improved panic-resuming driver with the
same recorded binaries. Reuse mode requires an exact SHA-256 manifest match and
repeats both import gates. The runner's final exit is **1**, correctly reflecting
the 24 x86 failures; both runtime probes exit **0**.

- [Actual build/check output](results/build.txt), [final runner output](results/runner.txt),
  [summary](results/summary.txt), [counts](results/counts.json), and
  [binary hashes](results/manifest.json).
- [x64 runtime output](results/x64-runtime.log) and
  [x86 runtime output](results/x86-runtime.log).
- Full suite output is stored as deterministic `*.log.gz` files in `results/`;
  raw uncompressed logs, metadata, protocol requests/replies and diagnostics
  remain in `build/win7/results/`. Use `gzip -dc` to inspect committed full logs.
- Two new Ghostty patches only emit the second test artifact, preserve slow
  safety for emitted optimized tests, and fix the two compile-time test
  portability assumptions. They do not alter production replacement code.

The stock Zig runner independently imports newer thread-alert, precise-clock,
and prefetch APIs. A disposable standard-library view supplies **test-only**
Win7 events for thread alerts, FILETIME for realtime, and a no-op for the optional
prefetch hint. The stock test runner, test functions, assertions, allocator,
I/O, leak checks and existing RtlWaitOnAddress implementation remain intact.
Event slots/handles live until process exit; this support is not a production
backport for long-lived thread churn. Full std.Io.Threaded remains unsupported
by the production toolchain without additional work.

The static import checker initially missed `RtlGetSystemTimePrecise` and
`NtSetInformationVirtualMemory`. One import-checked suite launch produced no
output/exit code. A safe GetProcAddress probe confirmed both exports were absent;
the guest agent stayed healthy. **The denylist is now fixed**, and the runner
also queries every imported symbol on the actual guest before launching tests.
Every executable printed `OK` from the static checker before execution.

An initial x64 Debug C run had 26 `FileNotFound` failures because snapshot tests
read fixture text as well as embedded bytes. The runner now pushes those files;
all 26 passed on the complete rerun. Every initial failure is retained in
[the exploratory extract](results/exploratory-debug-failures.txt). A Windows
command-quoting issue in directory setup was also corrected in the new runner.
The probe supplies diagnostic stderr writing/locking that TinyIo intentionally
omits and disables stack symbolization, avoiding another std debug-I/O import
path. None of these adapters changes the address-wait implementation tested.

## Still unverified

- Recommit failure is now verified under a process commit quota; see the addendum below.
  System-wide commit exhaustion is intentionally not exercised.
- Absence of every possible concurrency lifetime bug: no memory sanitizer was
  used; successful stress establishes the exercised schedules and invariants.
- Full Debug-suite completion with correctly packaged fixtures; the final
  suites are optimized with slow safety enabled. Individual historical Linux
  skip differences were not reconstructed.
- Windows large pages and non-page-aligned inputs outside mem.zig's contract.
- The upstream x86 decoder overflow remains unfixed. The snapshot golden cases'
  assertions after their early byte-comparison failure are not claimed as passed.

## Recommit failure under a process memory quota

Added and run 2026-11-05 from a worktree based on Voyager7 `27694ed`, with
Ghostty still pinned at `c7f68a7f48c6a5b357689eb8c2328bc2dab5d8ed`.
Only the two new x64 executables were built, in `nix develop`; neither full
Ghostty test executable was built for this task. No production patch changed.

**The real recommit failed.** The initial run reached the panic on iteration
**6**, exiting **3** in **47 ms**. After improving the launcher's timeout
reporting, the final end-to-end build and run reached the same panic on
iteration **4**, exiting **3** in **31 ms**. Both launcher runs exited **0**.
Iteration counts depend on scheduling; no fixed iteration count is asserted.

Commands used for the final build and run:

```sh
nix develop -c tests/win7/run-oom.sh
```

Final VM output (the two executables also each printed `OK: no known post-Win7
imports` during both build and launch checks):

```text
launcher_exit=0
child_exit=3 elapsed_ms=31 quota_bytes=67108864
PASS reserved MEM_COMMIT quota preflight error=1455 filler_bytes=45408256
ATTEMPT iteration=1 helper_committed_bytes=0
ATTEMPT iteration=2 helper_committed_bytes=0
ATTEMPT iteration=3 helper_committed_bytes=0
ATTEMPT iteration=4 helper_committed_bytes=0
thread 2888 panic: terminal memory recommit failed
Cannot print stack trace: stack tracing is disabled
PASS quota recommit panic iterations=4; no timeout or access violation
PASS guest agent responsive; no OOM processes remain
```

Evidence: [initial run](results/oom/first-run.txt),
[final transcript](results/oom/runner.txt), [child stderr](results/oom/child-stderr.log),
and [final executable SHA-256 hashes](results/oom/manifest.json). Before/after
process lists remain in `build/win7/oom/results/`.

### What this establishes

The launcher applies `JOB_OBJECT_LIMIT_PROCESS_MEMORY` with a 64 MiB limit
using `SetInformationJobObject(JobObjectExtendedLimitInformation)` before
resuming the suspended child. The parent remains outside the job. Microsoft's
[extended-limit documentation](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information)
defines this as a limit on a process's committed virtual memory.

The preflight fills a reservation until a commit fails (error 1455), verifies
that committing a different reserved page also fails, decommits one filler
page, and verifies that committing the other page then succeeds. It undoes
that exchange before starting the race. Thus `MEM_COMMIT` on an existing
reservation really is charged against the job quota on this Windows 7 guest;
no alternate failure method was needed.

The helper commits 4 KiB blocks in its own reservation and retains them. The
main thread resets a separate 4 MiB range using the **actual patched**
`terminal/mem.zig`, with `builtin.is_test == false`. There is no injected API
failure, API wrapper, delay inserted between the production calls, or code
change under test. The observed panic identifies the failed `VirtualAlloc`
after successful `VirtualFree(MEM_DECOMMIT)`. The helper's cumulative count
is sampled before each call: a zero in the final attempt line does not mean
it remained zero during the subsequent decommit/recommit interval.

The child uses Zig's default panic handler and Windows abort, which calls
`RtlExitUserProcess(3)` in this pinned toolchain. Only the existing diagnostic
I/O adapter and disabled stack tracing are supplied; `ghost.panicFn` (the
runtime probe's test-specific exit adapter) is **not** used. The parent checks
exit 3 and the exact panic message, rejects explicit failures and recursive
panics, and imposes a 30-second deadline. An access violation would have a
different exit status. The test reads the target only after `decommit`
returns successfully; the failed recommit executes `@panic` and never reaches
that read. This follows directly from control flow and the observed panic;
no memory-access tracing or sanitizer was used.

The parent sets `SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX` before creating
the child. Children inherit this mode, per Microsoft's
[SetErrorMode documentation](https://learn.microsoft.com/en-us/windows/win32/api/errhandlingapi/nf-errhandlingapi-seterrormode).
No dialog blocked either run. All guest paths stayed under `C:\v7work\oom`.
Before each run `tasklist` showed none of the protected test executables.
No other process was stopped. No reboot, pagefile change, or VM reconfiguration
occurred. **No adverse VM effect was observed:** the guest agent answered
post-run pings and task lists, and no OOM process remained. Only this child's
commit budget was exhausted; the shared system commit limit was not approached
by design.

### Production-policy assessment

**Recommend keeping zero-mode memory committed and explicitly zeroing its dirty
prefix, optionally using `MEM_RESET` before the zeroing.** This avoids releasing
the commit charge that another allocation can steal. It trades explicit zeroing
and retained commit for reliable continued use of the terminal's existing
memory. `MEM_RESET` alone does not guarantee zero bytes; the explicit memset is
essential. Its success must not be a prerequisite for zeroing already committed
pages. These semantics follow the documented
[VirtualAlloc behavior](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualalloc).
This recommendation concerns `.zero`; the separate `.strict` compression path
has a different contract. Retaining commit does not cure other allocations'
OOM failures, and should be evaluated against scrollback memory goals.

- **End the process:** once recommit has failed, aborting is a defensible last
  resort: the range is inaccessible and callers assume reusable memory. The
  observed implementation fails promptly instead of continuing with an invalid
  mapping. For a terminal emulator, however, an avoidable reset race should not
  end all work hosted by that process. Preserve commit rather than deliberately
  create a recoverability problem during an optional reset.
- **Retry with backoff:** a bounded retry might recover if a competing allocator
  releases commit soon. This test's helper retains its allocations, so backoff
  offers no assurance of recovery. During retries the mapping remains unusable;
  an unbounded retry can hang the terminal, and bounded retries still need an
  explicit final policy. This is weaker than avoiding the release.
- **Return an error:** the existing `bool` does not support a missing mapping.
  In `src/terminal/PageList.zig`, `CompressionScratch.deinit` and
  `destroyNodeExt` discard `.zero` results and return the item to a pool that
  requires zeroed, usable memory. The wasm teardown also discards that result,
  although it does not execute the Windows path. Simply returning `false`
  after failed recommit would publish inaccessible memory. Supporting this
  option requires redesigning callers and pool ownership so the failed range
  can be released or quarantined without reuse; teardown paths currently return
  `void`. Conversely, `compressPage` already checks `.strict` failure and retains
  the resident node, but that path uses `MEM_RESET`, not the zero-mode recommit.

The owner can choose a production policy separately; this commit supplies the
reproducer and evidence and leaves `patches/ghostty/0001-*` unchanged.

### Follow-up: zero mode keeps memory committed (adopted 2026-11-05)

The owner adopted the recommendation. Win7 zero mode in
`patches/ghostty/0001-*` now mirrors upstream's `DiscardVirtualMemory` path
with `MEM_RESET` in its place: clear the dirty prefix, then
`VirtualAlloc(MEM_RESET)`. The range never leaves the committed state, so
there is no recommit and no panic path. Physical pages can still be dropped.
A page the system dropped reads back as zero: Microsoft's
[VirtualAlloc documentation](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualalloc)
for `MEM_RESET_UNDO` says discarded data "has been replaced with zeroes".
A page it kept holds the zeros just written. Strict mode is unchanged.

The OOM child was changed to assert the new contract under the same 64 MiB
quota and competing helper: 256 rounds of fill, `.zero` decommit, full zero
check and recommit; the helper must commit **0** bytes throughout, and a commit
must still fail at the quota afterwards. Result on the Win7 x64 VM:

```text
launcher_exit=0
child_exit=0 elapsed_ms=1094 quota_bytes=67108864
PASS reserved MEM_COMMIT quota preflight error=1455 filler_bytes=45408256
ATTEMPT iteration=64 helper_committed_bytes=0
ATTEMPT iteration=128 helper_committed_bytes=0
ATTEMPT iteration=192 helper_committed_bytes=0
ATTEMPT iteration=256 helper_committed_bytes=0
PASS zero decommit kept commit charge iterations=256 helper_committed_bytes=0
PASS quota zero decommit progress_lines=4; no panic, timeout or access violation
PASS guest agent responsive; no OOM processes remain
```
