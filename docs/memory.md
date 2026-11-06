# Idle memory and visible-grid storage

Measured 2026-11-06 with release x64, WARP, Cascadia Mono v2407.24 sidecar,
80×24, three seconds after startup, interactive user Sal. Win10 runs cmd.exe;
Win7 displays the ConPTY-unavailable message. MiB means 1,048,576 bytes.

## Reproduce

```
export PATH=/nix/store/2g8sjq53xas3fplx76hvm2nrk2sslbrz-zig-0.17.0/bin:$PATH
flock /home/sal/dev/Voyager7/build/vm.lock env VOYAGER7_VM_LOCK_HELD=1 cargo xtask vm-memory
```

The suite runs both guests via schtasks /it, deploys sidecar fonts, collects idle
and tall snapshots, and restores the original display mode after the child exits.
It temporarily selects an advertised mode at least 1440 lines high because the
normal 1600×900 desktop restricts a resizable window to about 46 rows. It never
reboots a guest. Reports are `build/vm-desktop/{win7,win10}-memory-{idle,tall}.txt`;
private bytes and desktop dimensions are in the command output. Save that output
separately when comparing runs: the shared desktop harness overwrites its log.

`--diag-file PATH` enables diagnostic snapshots. Each snapshot also writes
`PATH.memory.txt`. Rust's global allocator counts live requested bytes, including
successful reallocations; Ghostty's custom allocator independently counts its
live requests (a subset of Rust's total). HeapWalk, under HeapLock, counts process
heap busy/free bytes and block overhead. VirtualQuery sums committed private,
mapped and image regions. None of these paths runs on the normal idle timer.
The external probe obtains PrivateUsage with GetProcessMemoryInfo.

PrivateUsage, committed MEM_PRIVATE and working set are different measures. Image
copy-on-write pages can contribute to PrivateUsage; entire read-only mappings and
images must not be added to it. Heap busy includes libraries using the process
heap directly. Counters are sequential snapshots, not an atomic process freeze.

## Before and after

| Measurement | Win7 | Win10 |
|---|---:|---:|
| Owner's initial idle private bytes, approximate MiB | 36 | 42 |
| Measured final idle private bytes | 28,213,248 (26.91 MiB) | 39,292,928 (37.47 MiB) |
| Final live Rust requests | 14,149,928 | 14,219,705 |
| Final committed private regions | 27,189,248 | 37,564,416 |
| Final process heap busy | 23,584,110 | 16,840,979 |
| Final process heap free | 510,240 | 557,728 |
| Final heap block overhead | 65,442 | 64,717 |

The initial figures were supplied with the task, not obtained by this census.
There is no controlled same-harness pre-change process snapshot: the initial
attempt was stopped because an outer lock and the harness's individual-call lock
blocked each other. Subsequent builds already included the cache reduction and
concurrent latency changes. The 9.09/4.53 MiB differences are descriptive, not an
isolated causal benchmark. Win7 repeat final-style runs ranged 26.8–27.2 MiB;
a final repeat measured 28,147,712 bytes (26.84 MiB) on Win7 and
39,346,176 bytes (37.52 MiB) on Win10. Both guests explicitly
passed the original-display-mode restoration assertion.

The exact row-cache reservation reduction is independently reproducible from its
capacity counters/tests: **7,040,928 → 871,296 bytes**, saving 6,169,632 bytes (88%).

## Attribution and budgets

These are idle targets for 80×24, not runtime failure thresholds. Scrollback,
new fonts, new glyphs and resizing legitimately increase live storage.

| Owned allocation / source | Win7 bytes | Win10 bytes | Idle budget |
|---|---:|---:|---|
| Ghostty terminal, screen pages and scrollback combined | 137,015 | 137,185 | 0.25 MiB; grow with actual history |
| Row cache | 871,296 | 871,296 | 1 MiB |
| Visible per-row instances | 2,949,120 | 2,949,120 | 3 MiB |
| Frame instance scratch | 2,973,696 | 2,973,696 | 3 MiB |
| CPU R8 atlas | 4,194,304 | 4,194,304 | 4 MiB |
| CPU RGBA atlas | 262,144 | 262,144 | 0.25 MiB |
| Screen cells and reserved grapheme strings | 583,680 | 583,680 | 0.6 MiB |
| Font-system configuration retained allocation delta | 39,327 | 39,327 | 0.1 MiB |
| Frame-building retained allocation growth | 12,861 | 16,868 | 0.1 MiB at startup |
| Other live Rust requests, by subtraction | 2,126,485 | 2,192,085 | 2.2 MiB |
| Total live Rust requests | 14,149,928 | 14,219,705 | 14 MiB |

The configuration delta brackets the entire font configuration call, after its
locals have dropped; it includes cosmic-text/fontdb metadata and mapping owners.
The build delta brackets frame building after Frame scratch allocation. It is a
phase measurement, not allocation stack tracing: it includes cosmic-text shaping,
font and Swash cache growth, and any other allocation during that phase. Swash
image payload capacities are **2,079 / 2,982 bytes**, already within these deltas,
not additional storage. The other-Rust bucket includes GlyphRun, bidi and bitmap
scratch, glyph lookup storage, render-state iterators, application/backend state,
and vector metadata. Those individual capacities are not all separately logged.
Ghostty's public allocator does not distinguish pages from terminal metadata or
scrollback; that internal split remains unmeasured. No claim of a precise split
between cosmic-text's private internal caches is made either.

Font data is **mapped, not copied onto the Rust heap**: platform `fonts::map` uses
read-only CreateFileMapping/MapViewOfFile, Engine::from_shared hands its Arc to
fontdb Source::Binary, and cosmic-text clones that Arc. The idle source-byte
counter is 714,804 on both guests, exactly the variable Cascadia sidecar's size.
Noto Emoji is not loaded in these idle runs (zero additional source bytes).
The sidecar task currently ships Cascadia only; Noto resources in vendor/ghostty
are not embedded by Voyager7. A discovered Noto fallback uses the same mapped
path. These observations do not measure private allocations caused by shaping or
rasterizing an emoji; those appear in the text/cache deltas when exercised.

D3D requests an R8 2048² texture and RGBA 256² texture (4.25 MiB of texel payload),
in addition to the CPU copies above. The instance buffer now follows submitted
frame demand; the old renderer reserved 69,632 × 48 = 3,342,336 bytes regardless
of grid size. Swap chains, render targets, WARP code/data and driver resources are
owned by D3D/DXGI. Their committed allocation sizes are not exposed by our counter.
The process-heap busy excess over Rust requests is **9,434,182 / 2,621,274 bytes**;
it is foreign process-heap allocation, not allocator overhead. The remaining
PrivateUsage beyond all live Rust requests is **14,063,320 / 25,073,223 bytes** and
includes that foreign heap storage, heap slack, stacks, graphics allocations and
private image pages. It is incorrect to label this entire residual “driver”.
HeapWalk's measured 65 KB block overhead and 0.5 MiB free storage are lower bounds
on allocator cost; heap segment/page slack is not separately attributed.

Provisional overall private-byte budgets are **30 MiB Win7 / 40 MiB Win10 WARP**.
Allow up to 1 MiB for block overhead plus retained free process-heap space at
startup. Foreign graphics/OS cost gets the remaining approximately 16/26 MiB;
that is a budgeting allowance, not a measurement of independent D3D ownership.
An allocation-stack/heap-segment capture is still needed to divide the residual
between D3D, WARP, driver and allocator slack. This census deliberately leaves that
uncertainty visible rather than guessing attribution.

## Changes and stopping point

RowCache now uses two circular payload arenas instead of reserving a maximum-size
key and instance vector in every entry. The arenas reserve 32 key bytes and four
instances per column per historical entry, with room for at least one maximum-size
row. Full keys, maps and float instances are retained without quantization. Ring
wrap invalidates overlapping entries before reuse. There is no miss-path Rust
allocation. Ordinary rows retain two generations (at most 64 historical entries).
Dense pathological rows evict history sooner; this is an explicit cache hit-rate
tradeoff, not pixel loss. Currently visible rows remain in their own frame buffers.
Wraparound/overlap, relocation, footprint, and zero-allocation cached-frame checks
cover this behavior. No universal frame-time equivalence is claimed for dense rows.

Further shrinking the CPU mask atlas would reduce glyph capacity and force atlas
rebuild/eviction; removing its CPU copy would change dirty upload and test paths.
Shrinking visible/frame instance bounds or grapheme storage would introduce
allocation during updates or reject existing supported content. These remain at
current bounds. The GPU instance buffer can grow when a larger frame is first
submitted; it then retains capacity, so growth may incur a transient driver cost.
No driver allocation or heap-compaction policy was imposed.

## Tall windows and validation

Surface dirty bits, bidi classes/bases and paragraph scratch now follow row count;
resize no longer clamps to 64. Visible instance reservations scale with columns ×
rows, and GPU instance storage has no independent 69,632-quad ceiling. History
cache entry count remains capped independently of Surface height.

Tests capture the last-row marker at 240×67 and 240×128. Both real desktops passed
at **212×74**, with client areas 1916×1414 (Win7) and 1924×1421 (Win10), after
Windows constrained the requested 1928×1800 client area to the temporary display.
The check verifies the reported grid exceeds 64 and that rendering/presentation
completed; it does not compare a screenshot of the last row. Tall private bytes:
105,914,368 / 133,332,992. Live Rust requests: 63,752,673 / 63,822,450. The largest
part is the two worst-case instance reservations, about 24.1 MB each; storage
remains proportional to the visible grid, not a global maximum grid.

Workspace lint and tests pass, including the approved text goldens without edits.
Release executable: **3,261,440 bytes**, below 5,000,000. WARP validation results
are recorded in the status document.
