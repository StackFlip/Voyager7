# S8 hook spike

Own PE32+ IAT replacement, documented Win32 APIs, Rust `no_std` + `alloc`.
Kernel32-only DLL, Win7 6.1 subsystem floor; GUI probe also imports user32.
No third-party hooking implementation. Source is experimental, not production ready.

```
nix develop -c env CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=scripts/s8-link.py cargo build --offline --manifest-path spikes/win7-console-hook/Cargo.toml --release --target x86_64-pc-windows-gnu
python3 scripts/s8-run.py win7 main
python3 scripts/s8-run.py win7 throughput
python3 scripts/s8-run.py win7 scenarios
python3 scripts/s8-analyse.py build/s8/win7-main
```

Runner takes `build/vm.lock` for each guest operation, checks Active interactive
session, uses a least-privilege InteractiveToken task, waits without holding the
lock, and deletes its task. All guest files live under `C:\v7\s8`.
`throughput` reads the existing S7 tree without modifying it.
`main` uses 21 order-rotated blocks, then 1000 ring-injected trivial launches.
`quick` uses one block and omits the 1000-launch sweep.
`scenarios` compares LF notices to WinEvent -1 scrolls, intentionally separately
from performance measurements. Neither runner nor binary manipulates owner windows.

CSV values are QPC ticks (10 MHz on the tested guests). `RUN` columns:
rep, workload, transport, injection status, exit code, injection ticks, total ticks,
LF notices received, DLL attach count. Injection statuses: 0 loaded, 1 safe WOW64
skip, 2 failure, 3 timeout, 4 CreateProcess failure. `RELIABILITY`:
rep, injection status, exit code, injection ticks, total ticks.
`MICRO`: wide, units, iterations, ticks, frequency, transport, rep.
`TRANSPORT`: ticks, frequency, transport, rep; 10,000 zero-payload notices.
The historical `off` TRANSPORT case also sends via the ring; exclude it.
`THROUGHPUT`: rep, workload, transport, status, exit, injection ticks, elapsed ticks,
attach count, received records. `ACCURACY`: rep, transport, scenario, status, exit,
LF total, count of dy=-1 WinEvents. `TOTAL` main: received, drops, sequence errors,
DLL attaches, WOW64 skips, propagation failures. VT hex is listener-received payload.

The ring is a bounded 1024-slot MPSC queue, serialized producers, acquire/release
sequence publication, event on empty-to-nonempty, and Sleep(0) back-pressure when
full. The consumer releases a slot only after processing it. Pipe notices use
a 24-byte header plus payload (zero-payload notices are 24 bytes); byte reads
reassemble partial frames, and a process-local lock serializes writes. Records
have per-connection sequence numbers. No cross-call notice batching is performed.
Plain writes send LF-only notices, not payload bytes. VT wide writes carry UTF-16LE
with a distinct record kind; conversion belongs downstream. VT is suppressed at
conhost. The shadow cursor handles ASCII/CR/LF/SGR only.

Important prototype boundaries: only the main image's eager IAT is patched;
GetProcAddress, subsequently loaded modules, delay imports, and managed framework
writes may bypass it. Mode and cursor track one output handle per process.
No shared resize lock, robust abandoned-producer recovery, session-specific random
IPC names/security descriptors, per-buffer parser state, or listener-death handling.
The initial suspended target may not enumerate kernel32; injection then assumes the
local system DLL address is shared on this boot. Replace that assumption for shipping.
The remote LoadLibrary thread's DWORD return is only a coarse success check; the
shared DLL attach count corroborates loading in the measured runs.


November 11 follow-up (Win7 only):

```
WIN7VM_DOMAIN=win7 python3 scripts/s8-sweep.py cost-20261111
WIN7VM_DOMAIN=win7 python3 scripts/s8-sweep.py throughput-final-20261111
python3 scripts/s8-settle-analyse.py build/s8/win7-cost-20261111
python3 scripts/s8-settle-analyse.py build/s8/win7-throughput-final-20261111
```

The sweep wrapper creates `build/s8/sweep.active` exclusively, removes it in
`finally`, and stops S8 processes on failure before releasing it. Tasks have a
40-minute limit; the wrapper times out at 2,500 seconds. Every guest operation
holds `build/vm.lock`. Never invoke these concurrently. Runner requires the
explicit `WIN7VM_DOMAIN=win7` environment variable.

New THROUGHPUT schema supersedes yesterday's: rep, workload, transport, injection
status, exit, injection QPC ticks, elapsed QPC ticks, process CPU 100ns,
conhost CPU 100ns, received records, cumulative LF count. QPC frequency is META.
Conhost is the single new conhost.exe seen across AllocConsole; no owner conhost
is measured. `type`: 2,500,000 bytes; `dir`: existing S7 tree; `lines`: 25,000
30-byte WriteFile calls. 21 blocks, off/ring/pipe rotated within each workload.
CPU is kernel+user GetProcessTimes; listener CPU is not included. `cost` runs
21 call-cost blocks without repeating yesterday's 1,000-launch reliability test.
`--cache` exercises CloseHandle/reopen and standard-handle file redirection.
WriteFile caches console identity (64 direct-mapped entries), serialized with
close, standard-handle replacement, duplicate and console-session transitions.
Coverage remains main-image IAT only, so production must cover every invalidator.
Analysis uses nearest-rank p95 and 10,000 percentile bootstrap resamples, seed 811,
for both absolute medians and within-block changes. Negative deltas are noise,
not claims of optimization. See the dated section in the report for conclusions.
