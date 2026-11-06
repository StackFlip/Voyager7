# Status and open items, end of 2026-11-06

Continues [plan-2026-11-05.md](plan-2026-11-05.md). Roadmap steps 2 to 5 are done in
their first form: CRT-free libghostty-vt, workspace and toolchain, Text Engine with
font discovery, sprites, bidi (ADR 0007) and a plain-text fast path, cell geometry,
the D3D11 Renderer with color glyphs, decorations and a row cache, and the ConPTY
Backend with keyboard input. Windows 7 starts and shows "ConPTY unavailable".

## Gates that exist

`cargo xtask lint`, `check-imports`, `size` (5 MB), `vm-smoke` (46 replays, window
smoke, ConPTY smoke on Windows 10), `vm-render` (WARP images checked on both VMs,
GPU output equal to the CPU reference for the owner's bidi lines), `vm-desktop`
(responsiveness on the real desktops). Every VM call is serialized with
`flock build/vm.lock`.

## Owner decisions

- The Windows 7 lag fix (W18) is confirmed on the real desktop by the owner.
- Raster hinting stays enabled by default. The owner saw no meaningful difference
  between hinted and unhinted Arabic.
- `bidi-arabic` (the owner's Arabic line) and `bidi-ligature-border` are approved
  and live in `tests/golden/`.
- A right-to-left ligature's spare width goes on the side that does not join, and
  splits evenly when neither side joins. On a joined side it is filled with kashida
  (U+0640), stretching the join: `علا` draws as `عـلا`. Joining uses Unicode
  `Joining_Type` (`crates/v7-text/src/joining.rs`).

Arabic policy implementation (owner-approved proposal, ADR 0007) now uses visible
soft-wrap paragraphs for pure-RTL base selection, erased-cell right alignment,
strong-L Unicode borders, alternate-screen/prompt exceptions, configuration and
joining context. Paragraph-wide levels remain deferred. The approved goldens
remain exact; the right-aligned Arabic golden is proved to be a 38-cell shift.

The owner approved `udhr-head`, `bidi-prompt-mixed` and `bidi-wrap-join`; they live
in `crates/v7-text/tests/golden/` and `approved_paragraph_goldens` checks them.

## Open engineering items

1. Memory: census and budgets are in [memory.md](memory.md). Idle now measures
   26.91 MiB (Win7) / 37.47 MiB (Win10); row cache is 871,296 bytes at 80x24.
   Internal Ghostty/cache and foreign graphics/heap residual splits remain open.
2. Surface row cap removed. Last-row tests pass at 240x67 and 240x128; real
   desktop checks pass at 212x74 on both guests, with grid-proportional storage.
3. Latency: app submission is now below 17 ms on both VMs. Win10 DWM/WARP
   compositor completion is about 21 ms; physical visibility remains unverified.
   See [the latency investigation](latency-2026-11-06.md).
4. Mouse input and selection are not wired (the bidi inverse map is ready).
5. Shaping of non-fast-path rows still allocates inside cosmic-text (about 75 per
   new row).
6. The Inspector (roadmap step 6), the Scraper (7) and the minimal Hook (8) are not
   started; Windows 7 has no Backend yet.

## Arabic policy verification

Each of the nine implementation commits passes `cargo xtask lint` (including the
Windows target) and `cargo test --workspace`. Allocation tests and all five
approved bidi goldens pass; no approved image was overwritten. The extended static
Cascadia test subset is documented in its README. The full-font 80-column render
is `build/udhr/udhr-arabic-80-rtl.png` (zero missing glyphs).

The release exe grew from 3,227,136 to 3,246,080 bytes (+18,944), below 5,000,000.
`cargo xtask size` and the Win7 import check pass. The desktop probe exposed an
existing import-parser assumption: small PE RVAs have four hex digits. The parser
now accepts these; injected CreateFile2 and UCRT imports still fail verification.

`cargo xtask vm-render` passes on win7 and win10, including the new page comparison
for Articles 1–3, mixed and OSC 133 prompts, and joining across a wrap. Comparison
uses the existing two-level channel tolerance and composites transparent CPU
padding onto the GPU's black clear surface, so overhanging marks are checked too.
All VM commands held `build/vm.lock`; no guest-agent failure or reboot occurred.

`cargo xtask vm-desktop` passes on both: Surface-to-frame 15 ms (win7), 47 ms
(win10), with all Presents below 50 ms. The first Windows 10 run, concurrent with
CPU-heavy host tests, failed this timing check at 93 ms; an isolated rerun passed.


## Latency investigation outcome

QPC tracing now separates keyboard receipt, pipe writes/reads, reader-to-UI handoff,
VT parsing, dirty marking, frame/upload, Present and diagnostic compositor completion.
The old 47 ms number included diagnostic file IPC and did not measure visibility.
Sync interval 0 removes a measured 17.4 ms Win10 Present stall; QueryInterface-based
IDXGIDevice1 queue limiting caps queued frames at one. Win7 retains blt/discard and
immediate dirty-only rendering. No idle polling or normal compositor wait was added.

Representative isolated `vm-desktop` results: all 21 assertions pass on each VM. Win7 is
9.367 ms to submission; Win10 is 6.460 ms to submission and 21.086 ms through
DwmFlush completion. Gates are 17 ms submission on both, plus 35 ms compositor
completion on Win10. This does not claim the 17 ms visibility target is met:
desktop capture did not observe the changed pixels, and compositor completion is
a bound rather than physical scanout. Flip/waitable swap chains and precise
WARP-versus-DWM attribution remain untested. Full before/after stages and repeat
results are in [the investigation](latency-2026-11-06.md).

Final workspace lint and tests pass. `cargo xtask size`: **3,261,440 bytes**,
below the 5,000,000-byte budget (includes concurrent memory/Surface changes).

Last verification against the combined memory/Surface executable also passes all
21 assertions on both VMs: Win7 submission 11.387 ms; Win10 submission 11.516 ms,
compositor completion 19.234 ms. Windows 10 desktop pixels remain unobserved;
Win7 capture observes a change by 27.198 ms after posting, an IPC/capture bound.


## Memory and Surface outcome

The row cache uses bounded shared circular payload storage: 7,040,928 -> 871,296
bytes at 80x24, with full key comparison and no cache-miss allocation. Dense rows
can evict history sooner. CPU instance reservations track visible grid dimensions;
GPU instance storage grows with submitted demand. Dirty/bidi arrays now scale with
visible rows, and the 64-row resize clamp is gone.

`cargo xtask vm-memory` adds an opt-in live-allocation/HeapWalk/VirtualQuery census
and an interactive tall-window check under the VM lock. Both guests passed at
212x74; the probe temporarily used an advertised taller display mode and restored
the original mode. Idle PrivateUsage was 28,213,248 / 39,292,928 bytes (Win7/Win10).
The original 36/42 MiB figures were owner-supplied; no controlled census baseline
was captured. Exact counters, budgets, source mapping behavior and unseparated
foreign-memory costs are documented in [memory.md](memory.md).

Workspace lint and tests pass, including all approved text goldens; none changed.
The release exe is 3,261,440 bytes. Remaining limits: foreign D3D/WARP/heap costs
are measured as residuals, not individually attributed; Ghostty pages/scrollback
and individual cosmic-text internal caches are not independently tagged.

`cargo xtask vm-render` passes on both guests: WARP baseline images, bidi style,
ADR 0007 UDHR/mixed/prompt/wrap joining, and CJK/emoji foreground coverage. All
VM work held the shared lock; no guest-agent outage or reboot occurred.
