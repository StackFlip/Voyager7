# Windows 7 backend — 2026-11-11

Working scraper backend; measured latency and Unicode representation limits are recorded below.

Baseline standalone-min: 4,256,256 bytes.

Design: private mode of the existing no_std executable, one process and hidden
console per Surface. This preserves standalone packaging and reuses the bounded
ConPTY pipe reader and UI wake coalescing. Parent owns a kill-on-close job; agent
is assigned before resuming, descendants inherit membership. No nested Win7 jobs.
Microsoft Console API documentation is the implementation source.

The scraper remains observational: without hook scroll notices, output that
scrolls out between samples can be lost. No lossless claim is made.

Progress checkpoints:

- Linux workspace tests passed after initial implementation; the final run must
  include the added portable clock, notice-sequence and input-field tests.
- Windows lint passed before the latest Win7 shell-handle correction.
- Win10 headless probe: agent exit 0, 2,581 VT bytes, marker observed in stream.
- First Win7 probe: agent exit 1 and blank initial screen. Explicit inheritable
  console standard handles are being corrected; this is not a passing seam test.
- A resize barrier now pauses the agent and drains the old geometry before the
  application resizes the terminal. Pipe output frames carry VT or barrier ACKs.
- Shared-memory hook adapter types live in scraper `notices`: sequence gaps force
  reconciliation; LF counts wake polling but are never treated as scroll counts.
  A VT notice requests ownership handoff. Hook code/transport is not implemented here.

Configuration: `v7-conpty = scraper` / `--v7-conpty=scraper` forces scraping on
Windows 10; auto selects it when the system ConPTY API is absent. WinEvents are
not registered. Polling backs off from 16 to 256 ms, with input shortening the
next deadline to a frame. Pipe commands are capped at 4 KiB; snapshots at the
existing 1,048,576-cell cap (2048 retained rows in the reader); diff output at
8 MiB; the UI ring remains 64 KiB with backpressure.

## First quiet Win7 measurements (before input wake and retained-buffer recovery)

Raw files are preserved in `build/b7/baseline-poll/`. These are diagnostic pipeline
measurements, not presented-frame latency. Median / p95 use sorted index floor(.95*n).

| Metric | Median | p95 | n |
|---|---:|---:|---:|
| Input injection to VT arrival | 47.042 ms | 78.198 ms | 21 |
| Idle app + agent + conhost CPU, per ~1 s | 0 ms | 0 ms | 7 |
| dir /s, plain conhost, 1000 files | 306.563 ms | 328.851 ms | 7 |
| dir /s, scraper pipeline, 1000 files | 531.912 ms | 562.016 ms | 7 |
| type, plain conhost, 1,000,000 ASCII bytes | 1974.029 ms | 2505.376 ms | 7 |
| type, scraper pipeline, same file | 2477.384 ms | 3029.752 ms | 7 |
| Numbered 3000-line burst, missing unique numbered rows | 2100 | 2100 | 1 |

The first latency instrumentation slept 1 ms between checks (which Win7 can round
up to its system clock interval), so it includes polling quantization. The new
input wake removes the fixed Sleep(16) loop; revised instrumentation yields with
Sleep(0) while measuring. Idle sampling uses Process.TotalProcessorTime and has
coarse Windows accounting resolution: zero recorded ticks is not an exact zero
CPU claim. Conhost is identified through GetProcessIdOfThread on its window thread.
Plain conhost throughput uses CREATE_NEW_CONSOLE + SW_HIDE, default geometry;
scraper uses 80x24 over 2048 retained rows and includes agent startup and drain.
The comparison is end-to-end elapsed time, not a controlled equal-geometry syscall
microbenchmark. Commands finish successfully; no displayed-frame timing is claimed.

Burst loss motivated reading the entire retained buffer only after viewport
saturation. Two surviving distinct console rows locate a multi-screen shift; the
newly read departing rows are supplied as scrolled_out. Blank/repeated rows and
output exceeding the retained buffer between samples remain observational limits.

## Width correction

The pinned libghostty-vt already exposes ghostty_unicode_codepoint_width. v7-vt
now exposes a safe allocation-free wrapper, and the diff calls that exact table;
there is no parallel handwritten Unicode table. Narrow glyphs in conhost LVB
lead/trail pairs receive an explicit blank tail and cursor position. Separate
zero-width units receive a spacing base in their own cell, then explicit cursor
positioning, so an acute mark cannot attach to the preceding e. The spacing base
is visible in terminal text extraction as space + mark. Wrap is temporarily enabled
for this operation so a combining unit at the right edge also stays in its cell.
The oracle tests check these columns, including the right edge. The steady-state
allocator test now exercises combining and mismatched-width lead/trail paths.
Win7 storage observations are pending the dedicated WriteConsoleW/readback probe.

### Actual Win7 width observations

`build/b7/win7-width.txt` is the raw WriteConsoleW + ReadConsoleOutputW record.
Under Consolas / CP437, `e` U+0065, acute U+0301, `Z` U+005A occupy columns 0,
1, 2, each with attributes 0007. `→ ① ─ 中Z` occupies columns 0..7, all
attributes 0007, including the ideograph as one conhost cell. SetConsoleOutputCP(936)
returned false and GetConsoleOutputCP remained 437. Requesting SimSun returned
success but GetCurrentConsoleFontEx reported Terminal, so the CJK font was not
available; raster conversion changed the acute to U+0027 and circled one and the
ideograph to U+003F. No CP936 lead/trail observation is claimed on this guest.
The ambiguous-width lead/trail oracle is a synthetic Console API cell fixture.

A conhost single-cell ideograph is a further representation limit: Ghostty's
Unicode table assigns width two. CUP restores subsequent column positions, but
ordinary VT cannot force that glyph into one Ghostty cell; painting its following
cell can erase the wide glyph. This case does not have glyph-perfect equivalence.
The requested separate-mark and narrow-symbol-in-wide-pair cases are covered.
The separate combining cell is normalized to a spacing base plus the mark;
copying terminal text therefore includes that base. No glyph is attached to e.

### Second quiet measurement checkpoint

`build/b7/wake-initial/` preserves the second raw measurements. Input-to-VT:
31.495 ms median, 32.393 ms p95, n=21. Idle CPU recorded 0 ms median/p95,
n=7 one-second samples. dir plain/scraper median 365.077/588.044 ms,
p95 376.719/620.398 ms (7 each). type plain/scraper median
1987.217/2591.787 ms, p95 2287.893/3197.138 ms (7 each).

The first burst diagnostic accidentally used Ghostty's default scrollback cap,
so its "lost" count includes terminal eviction and cannot isolate scraper loss.
The revised diagnostic configures the same 10 MB cap as the application before
counting missing rows. Final burst results below supersede those early counts.

## Final scraper checkpoint

The Windows 7 fallback is wired through SurfaceInput; force it with
`--v7-conpty=scraper`. Shell-integration OSC injection is disabled for this path,
because Win7 conhost would print those escapes before scraping. The Inspector
identifies the scraper. A blocking one-byte pipe lookahead and two auto-reset
events wake input immediately; adaptive deadlines still coalesce reads. The small
mailbox has process lifetime, avoiding a cancellation/free race when the agent
exits with a blocked pipe read. Agent and shell trees are bounded by the parent's
kill-on-close job, installed before the agent resumes. Console handle inheritance
is requested at CreateFileW time (SetHandleInformation is insufficient on Win7).
The shell command is quoted as one argument and reconstructed without losing its
internal quotes. The executable remains no_std + alloc with no extra sidecar.

Both guest seam probes passed: echo, dir, cls, dir /s, typing, Esc, Ctrl+C,
100x30 resize and exit 0. Visible ASCII cells are compared with a separately read
real console snapshot; palette/Unicode/style oracle coverage is portable. The
snapshot file retains raw console CHAR_INFO and the terminal dump for inspection.
The numbered burst validates scrollback independently against cmd's known output:
all 3000 unique numbered lines appear exactly once and in chronological order.
This is one workload/trial; the retained-buffer and repeated-row limits still apply.

| Final metric | Median | p95 | n |
|---|---:|---:|---:|
| Input injection to VT arrival (headless, not GPU presentation) | 31.487 ms | 32.341 ms | 21 |
| Idle app + agent + conhost CPU per ~1 s | 0 recorded ms | 0 recorded ms | 7 |
| dir /s, plain hidden conhost, 1000 files | 365.077 ms | 376.719 ms | 7 |
| dir /s, scraper, 1000 files | 588.044 ms | 620.398 ms | 7 |
| type, plain hidden conhost, 1 MB | 1987.217 ms | 2287.893 ms | 7 |
| type, scraper, 1 MB | 2591.787 ms | 3197.138 ms | 7 |
| Missing lines from a 3000-line numbered burst, 10 MB terminal cap | 0 | 0 | 1 |

Final input/burst/idle: `build/b7/win7-metrics.csv`, `.burst`, `win7-idle.csv`.
Throughput: `build/b7/wake-initial/win7-throughput.csv`, measured binary
`build/b7/measured.exe` with `measured.sha256`; later changes affect diagnostics,
Inspector naming, source factoring, and the resize barrier race check. There is
no claimed statistically resolved throughput overhead estimate. Idle accounting
has coarse Windows resolution, and excludes shared-system-process work.
The input latency misses the one-refresh alpha budget. Presented-frame latency
was not measured; the headless measurement ends at decoded VT arrival.

Screenshot: `build/b7/win7.png` (Voyager7 cmd session, WARP, no owner windows).
No installer paths, desktop files, or approved goldens were changed; no commits.

Gates at the scraper checkpoint: lint passed (`lint-final4.txt`); workspace tests
passed, 324 (`tests-final3.txt`); package and Win7 imports passed
(`package-final2.txt`); both guests passed 46/46 fixtures (`vm-smoke-final.txt`).
Standalone-min is 4,304,384 bytes versus 4,256,256: +48,128 bytes (1.13%).
A later lint rerun (`lint-done.txt`) encountered the concurrently edited hook DLL's
loader.rs:112 cast lint; no hook files are owned or intentionally edited here.

Primary contracts: [console handles](https://learn.microsoft.com/en-us/windows/console/console-handles),
[ReadConsoleOutput](https://learn.microsoft.com/en-us/windows/console/readconsoleoutput),
[SetConsoleWindowInfo](https://learn.microsoft.com/en-us/windows/console/setconsolewindowinfo),
[job objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects),
and pinned Ghostty `include/ghostty/vt/unicode.h` / `src/unicode/main.zig`.

Final regression: an isolated UTF-16 high surrogate is normalized to U+FFFD
without padding over an unchanged next cell; a new oracle test covers that case.
The package size remains 4,304,384 bytes after this fix. Cleanup logs confirm no
B7 processes and no B7 scheduled task on either guest; the owner session stayed
active. Win7 cleanup uses WMI after a separate PowerShell query failed to start.

## Final gates (superseding intermediate concurrent-hook lint failures)

- `nix develop -c cargo xtask lint`: PASS, `build/b7/lint-final7.txt`.
- `nix develop -c cargo test --workspace -- --test-threads=1`: PASS, 325 tests,
  `build/b7/tests-done.txt`.
- `nix develop -c cargo xtask package`: PASS, including executable and hook DLL
  Win7 import checks, `build/b7/package-done.txt`.
- `nix develop -c cargo xtask vm-smoke`: PASS, 46/46 unchanged approved fixtures
  on each guest, `build/b7/vm-smoke-done.txt`.
- Final standalone-min: 4,304,384 bytes, +48,128 bytes. SHA-256
  `12a99258ca416d5f6708997216cb9a807cca8633931c12878c7accd095f570e2`.

Remaining acceptance limits: presented-frame input latency has not been measured;
headless input latency exceeds one refresh. Single-cell conhost CJK glyphs cannot
be faithfully represented by the current standard-VT-only stream; explicit CUP
preserves subsequent columns but does not force a wide Ghostty glyph narrow.
This backend is working, with these limits documented; it is not a claim that all
alpha performance budgets or all font/code-page layouts are solved.

## Theme colours and cmd metadata correction (B7C)

The agent captures `wAttributes` and `ColorTable` from
`CONSOLE_SCREEN_BUFFER_INFOEX` **before** starting the shell. Defaults are the
startup foreground/background nibbles, fixed for the session, including resize;
they are not the latest `wAttributes`. Matching channels emit SGR 39/49.
Other channels use the theme's ANSI palette, with the existing Windows BGR to
ANSI RGB permutation. Thus cmd `color 1F` selects Windows blue (1, ANSI 4) and
bright white (15), rather than redefining the defaults. `color 07` restores the
startup pair on the usual 0x07 console. Initial conhost RGB values never overwrite
the theme. Only entries changed from the captured palette emit OSC 4; returning
to the captured entry emits OSC 104, including after a full repaint/resize.
The diff retains the last successfully emitted palette for that resize case.
The Ghostty oracle covers default channels, a nonstandard startup pair, `color
1F`/`07`, palette mutation/reset and a full repaint reset. The zero-allocation
conversion test remains green.

The first stream includes the inherited starting directory as OSC 9;9. Cmd's
existing cwd observer is enabled without inserting VT into the Win7 PROMPT.
The hidden console is initially titled with the shell executable, so cmd inherits
`cmd.exe`, rather than the private agent executable. Each refresh tick polls
`GetConsoleTitleW` using reusable buffers and emits OSC 2 on change. The existing
tab policy then shows cwd at a prompt, the command during execution, and honours
explicit user console titles, as for ConPTY.

The hook seam is `v7_backend_scraper::notices::CWD_RECORD_KIND = 4`: protocol v5
UTF-16LE absolute paths, no NUL, 4096-byte chunks, after a
successful `SetCurrentDirectoryW`. The listener must filter to the root shell PID
so a transient command cannot replace the shell's cwd. `CwdNotice::from_record` decodes complete records (boundaries 3) into preallocated
scratch and validates the path. It safely rejects fragmented notices until a bounded
listener assembler exists. Its Display implementation emits OSC 9;9 and is used for the
agent's startup report. The hook crate/transport is not changed here. The concurrent hook now defines kind 4 in protocol v5; the UTF-16LE adapter matches
that format. Fragmented/oversized records must be dropped until assembled. Until that transport is connected,
`cd` leaves the scraper tab at its initial directory. No prompt-text heuristic is
used: PROMPT is configurable, output can resemble a prompt, and wrapping/input
editing make that inference unreliable. The documented `GetCurrentDirectory`
queries the calling process, not the child. No PEB or undocumented API is used.

Primary contracts: [buffer attributes and palette](https://learn.microsoft.com/en-us/windows/console/console-screen-buffer-infoex),
[console titles](https://learn.microsoft.com/en-us/windows/console/getconsoletitle),
[current directory](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getcurrentdirectory).

B7C verification: `build/b7c/overview.png` compares before/after on both guests
and inbox ConPTY on Win10, with individual startup, colour, cd, running-ping and
returned-prompt captures alongside it. `pixels.txt` samples terminal/tab pixels:
Win7 before #000000/#282c34, Win10 before #0c0c0c/#282c34; both after
#282c34/#282c34. `color 1F` is #81a2be with #eaeaea foreground on both scraper
guests and ConPTY; `color 07` restores #282c34. This verifies the fixed startup
pair against ConPTY. Startup and running-command titles match; after cd and the
returned prompt, scraper retains C:\v7\b7c while ConPTY reports C:\Windows,
which is the documented missing hook-transport integration, not a claimed pass.

Gates: 333 workspace tests pass (`tests-complete.txt`), including zero allocations
per diff; package/import checks pass (`package-complete.txt`); 46/46 unchanged
fixtures pass on each guest (`vm-smoke-done.txt`). Full lint reaches the concurrent
hook's large-stack-array errors in `src/directory.rs:35` and `src/probe.rs:296`
(`lint-complete.txt`);
Windows Clippy for our crates and portable all-target Clippy pass
(`targeted-clippy.txt`, `portable-clippy.txt`). Final standalone-min is 4,310,016
bytes versus 4,304,384: +5,632 bytes (0.131%). Its SHA-256 is
`b22b4d937936e1bab67678cd6e5752265cc2236852c7f973f5d3d8f2eb9951de`, identical
to the executable used for the final captures and VM smoke. Both guests remain
signed in; B7C tasks/processes and C:\v7\b7c were removed (`*-cleanup.txt`).
No approved goldens or owner installation/desktop files were changed. No commits were made.

## B7D: viewport reconciliation, cursor policy and `+boo`

The reader mistook window-top movement for known scrolling, inferred scrolling
across projection changes, and exited with error 87 on backing-buffer resize.
The acquisition baseline reproduces that exit after PowerShell sets BufferHeight
(its caller reports pipe error 232). It also sampled cursor/window metadata before
reading concurrently changing cells. Geometry changes now force an explicit
viewport repaint and cursor placement; buffer resize reallocates bounded storage;
metadata is checked again after acquisition and torn frames are retried. Program
window-size changes are fitted to the Surface without shrinking the backing buffer.
Until trustworthy hook records are connected, the agent uses known-zero scrolling,
trading scraper scrollback accumulation for authoritative visible cells.

The owner's exact overwrite trigger is **not established**: the original build
passed the continuous small-directory exit/clear sequence. These fixes address
observed torn sampling and demonstrated unsafe geometry handling. The old seam
resized after every check, masking continuity errors; it now continues through
input barriers, compares every visible cell's text/colours and the cursor, and
covers saturation, PS exit, PS cls/Clear-Host, cmd cls, buffer resize and explicit
window movement. Both guests pass. Opt-in V7_SCRAPER_TRACE and V7_TERMINAL_TRACE
record timestamped metadata, repaint decisions and terminal frames.

Conhost's startup cursor size previously overrode the terminal configuration on
every frame. The diff captures that size before launching the shell and preserves
the configured style until a client changes it; visibility remains independent.
Returning to startup size restores the terminal default. Oracle tests cover an
existing bar cursor, size overrides, both window directions, clear-to-top and resize.

`+boo` inspected inherited GUI-process handles before attaching. Moreover, a
zero-byte write incorrectly validated unusable inherited console handles through
voyager7.com. Attachment now retains usable redirected streams and opens fresh
CONIN$/CONOUT$ handles when inherited handles remain invalid. Both the GUI exe and
waiting voyager7.com launcher report the 100×41 requirement at 80×24 and unsupported
VT at 110×45 on Win7; inside Voyager7 the unsupported-VT message is visible.
The launcher exists as voyager7.com on both installations. No Console API renderer
was added: that session fallback would also need the scraper to follow active
screen buffers. The future hook can accept VT when the terminal/hidden window is
large enough. Contracts: [attachment](https://learn.microsoft.com/en-us/windows/console/attachconsole),
[console handles](https://learn.microsoft.com/en-us/windows/console/console-handles),
[buffer/window coordinates](https://learn.microsoft.com/en-us/windows/console/console-screen-buffer-infoex),
[buffer sizing](https://learn.microsoft.com/en-us/windows/console/setconsolescreenbuffersize),
and [cursor size](https://learn.microsoft.com/en-us/windows/console/setconsolecursorinfo).

Evidence: build/b7d/overview.png, per-guest frame traces, seam reports, CLI stderr
and before/after images. Win10 desktop captures were white, so the overview uses
renderer readbacks; both raw forms are retained, alongside inbox ConPTY readbacks.
Final lint, all 335 workspace tests, package/import checks and vm-smoke pass;
46/46 approved fixtures remain pixel-identical on each guest. Standalone-min is
4,315,136 bytes versus 4,310,016: +5,120 bytes (0.119%). Final SHA-256:
9c088d93be8c99265031fe8bb8ba1d25a82c327959bacb961b778b0420e92cf5.
Final gate logs have the -final suffix; package-final.txt and tests-final.txt are
complete. Both guests remain signed in; B7D tasks, processes and guest directories
were removed. No owner installation/desktop files, approved goldens or hook source
were changed by B7D. No commits were made.

## B8: hook integration

Initial inspection: the shell is created running, no Endpoint is opened, and
reconciliation always supplies `dy=Some(0)`. The adaptive clock enforces a
16 ms minimum after a sample, followed by Win7 wait quantization. This explains
an additional frame before VT arrival; GPU presentation remains unmeasured.
Both guests report an Active owner console session at preflight. Baseline artifact
sizes are saved in `build/b8/sizes-before.json`. No B8 guest windows exist yet.

The v5 LF record counts accepted LF characters, **not** buffer scrolling. Exact
history also needs acquisition/writer synchronization: draining a notice does
not freeze conhost, and queue capacity alone does not prevent 2048 retained rows
being overwritten. Raw LF counts must never be passed directly as `Hints.dy`.

B8 checkpoint 1: suspended launch/coverage ACK, ring activity in the input wait
set, root-PID cwd assembly and conservative whole-viewport VT ownership are wired.
The viewport is conservatively owned because streamed VT can address any row.
Handoff requires an empty queue and no tracked live writer retaining virtual VT
mode; it forces a full scraper repaint. Portable tests exercise retained ownership,
sequence gaps, root/child cwd filtering, malformed/oversized paths and immediate
clock wake. The first workspace test run and lint pass (`build/b8/tests.txt`,
`lint.txt`). These are intermediate checks, not final integration acceptance.

Cursor barriers use the agent's libghostty-vt model of the emitted stream, including
scraper bytes. GetConsoleScreenBufferInfo/Ex retain native access validation and
use the ordered VT cursor. The added response storage changes the mapping layout
to protocol **v6** (cwd remains kind 4); v5 mappings are rejected. This needs guest
stale-cursor and mixed-writer validation before it can be considered complete.

Packaging now adds the DLL to zip/setup. Standalone packaging appends the DLL,
its SHA-256 and a bounded footer. Extraction uses the Windows LocalAppData known
folder and a content-addressed directory created with a protected user-only DACL.
Existing directories are read-only: never repaired or written. File/directory
handles deny writes/deletion through hash validation and injection. CNG checks
both embedded and cached bytes. Uninstaller includes the new DLL.

Owner update: the Win7 throughput limit is now **5%**, assessed using paired
alternating medians and confidence intervals for type 1 MB, dir /s and small lines.
The original hook-only +7.0/+6.5/+13.1% medians are baselines, not acceptance.

### B8 checkpoint — owner-requested pause, 2026-11-11

**Paused explicitly for laptop shutdown. No commits.** All source edits are saved.
This is unfinished integration work, not an acceptance or performance result.

Done on disk:

- `scraper.rs::start_shell` creates the shell suspended, calls
  `scraper_hook.rs::Hook::inject`, then resumes. Injection requires coverage ACK;
  failure/WOW64 produces one OutputDebugString line and retains scraping.
- `scraper_wake.rs::Wake::wait` waits on input and ring events. `Clock::dirty`
  bypasses input frame coalescing; the safety poll/input recheck remain.
- `scraper_hook.rs::Hook::drain` forwards VT and emits assembled root-shell cwd
  as OSC 9;9. `cwd.rs::Cwd::observe` has portable fragmentation/filtering tests.
- `ownership.rs::Ownership::reconcile` defines conservative whole-viewport
  handoff after the ring is empty and all tracked VT writers leave mode/exit.
  `Hook::track` retains synchronization handles rather than trusting PID reuse.
- Query plumbing: `modes.rs::{Modes::answer,Modes::answered}` and
  `transport.rs::{Endpoint::query,Endpoint::answer}`; DLL
  `query.rs::{info,extended}` intercept GetConsoleScreenBufferInfo/Ex.
  Wire layout is now **6**, not the original 5; cwd kind remains 4.
- `xtask/src/package.rs::ARCHIVES` puts the DLL beside the installed/zipped exe
  and appends a hash-checked DLL overlay to the packaged exe.
  `hook_cache.rs::image` extracts into protected LocalAppData storage and locks
  cached files against replacement during injection. `install.rs::remove` lists
  the DLL. These cache/installer changes have no guest acceptance yet.

In progress / exact seams requiring review before continuing:

1. `scraper_hook.rs::Hook::drain` merely accumulates `line_feeds`; **it does not
   yet supply trusted known-dy/history to the diff**. `scraper.rs::reconcile`
   still uses `Hints { dy: Some(0), .. }`. Exact scrollback is NOT restored.
   Implement bounded writer/acquisition synchronization before enabling it.
2. `scraper.rs::Reconciler` has an agent libghostty-vt model of emitted bytes;
   `reconcile` currently calls Terminal::resize on every acquisition. Restrict
   this to actual geometry changes (steady-state allocation/performance risk).
   Initial model dimensions are currently the backing-buffer rows; establish
   the actual viewport before accepting query barriers or VT. Ensure resize
   commands update this model even while VT owns the viewport.
3. `query.rs::position` currently falls back to native metadata on response
   failure; that is stale during VT ownership. Define explicit failure behavior.
   `Hook::drain` answers barriers only for VT-mode buffers; ordinary Dirty notices
   are not acquisition acknowledgments. Do not reuse this as legacy backpressure
   without implementing the corresponding non-VT acknowledgment path.
4. `Hook::track`/`drain` and `Ownership` need guest tests for rapid mode changes,
   exited writers, queued VT and nested shells. Shared mode can change before
   queued records are consumed. Full repaint after handoff is implemented, but
   the guest behavior is unverified. `pump` temporarily has a documented
   too-many-lines allowance; factor the tick state when ordering is settled.
5. `hook_cache.rs::image`, `open`, `sha256` need guest first-use/reuse, corrupt
   cache and hostile/preexisting-directory tests. Existing directories are never
   written; failed validation falls back. Runtime CNG is not yet exercised here.
6. `crates/voyager7/src/scraper_smoke.rs::run` now uses C:\v7\b8 for its test
   cwd. `build/b8/seam.py` is a temporary adaptation of B7D's seam driver.
   Its first launch was stopped at the owner's request; no pass is claimed.

Measurements and gates taken so far (all of them):

- Guest preflight: Win7 and Win10 reported Active owner console sessions. No
  desktop capture or renderer readback has been taken in B8.
- `build/b8/portable.txt`: initial scraper portable tests, 10/10 pass.
- `build/b8/tests.txt`: workspace run, **340 tests pass**, single-threaded;
  this predates some later source edits. `build/b8/lint.txt`: all lint stages
  pass, also an intermediate source checkpoint. Earlier lint logs record fixed
  compile/style errors; they are not remaining gate failures.
- `build/b8/package-baseline.txt` and `package-integration.txt`, `package-query.txt`,
  `package-cache.txt`: successful intermediate package/import checks. Latest
  package-cache checks exe imports and DLL kernel32-only/Win7 imports.
  No B8 vm-smoke run yet. Existing approved goldens were not edited.
- **No new latency, throughput, idle-CPU or scrollback metrics were measured.**
  No alternating trials/CIs exist for B8 yet; no target is claimed met. The
  earlier B7/H8 measurements elsewhere in this document are historical baselines.
- Latest packaged artifact sizes versus pre-edit `sizes-before.json`:

| Artifact | Before bytes | Latest packaged bytes | Delta bytes |
|---|---:|---:|---:|
| standalone-min exe (overlay included) | 4,315,136 | 4,432,940 | +117,804 |
| zip | 14,068,356 | 14,146,166 | +77,810 |
| installer | 14,200,895 | 14,278,856 | +77,961 |
| no-font installer | 2,763,354 | 2,841,140 | +77,786 |
| setup stub | 133,120 | 133,120 | 0 |
| hook DLL | 79,872 | 83,456 | +3,584 |

The linked exe before overlay is 4,349,440 bytes; overlay adds 83,500 bytes.
Latest packaged standalone SHA-256:
`05e671c8d52561018fa1d7c2a36bf5aca4280de262147768a1a62c4b6d59577d`.
The stopped seam used `build/b8/initial.exe`, **an earlier** 4,344,832-byte
non-overlay build, SHA-256
`803b80ee4fcbd01726a95bece08860974980d93de5d0fcadf49da17e5a498dc3`.
Do not mistake it for the latest packaged cache build. No DLL size-reduction
experiment or hot-path optimization has yet been made.

Resume in this order:

1. Read this checkpoint and `git diff`; confirm both guests are signed in.
   Cleanup evidence is `build/b8/{win7,win10}-cleanup-pause-final.txt`.
2. Finish authoritative query/resize ordering, timeout behavior and handoff tests;
   run the S8 stale-cursor probe and mixed shell sequence on both guests.
3. Implement trusted legacy scroll acquisition/backpressure; verify ordered
   3000-line burst, dir scrollback, resize storm and conhost cell oracle.
4. Validate packaged standalone extraction/hash/cache protections and sidecar
   installation. Build a fresh binary; do not reuse `initial.exe`.
5. Run all requested guest seams, including +boo at >=100x41, VT colours,
   cwd/title, cmd/PS2/nesting, cls/Clear-Host, Ctrl+C, Esc and resize.
6. Instrument keypress through presented frame for cmd/PowerShell. Establish
   alternating Win7/Win10/plain/scraper-hook/inbox-ConPTY baselines with n,
   median/p95 and paired bootstrap CIs before optimizing.
7. Optimize hook hot path with measured variants: LF scan, cached handles,
   bounded notice coalescing with exact LF sum and no lost final notice, and
   shared listener-awake/event signaling. Re-run abandonment, listener death,
   resize race and 1000-launch soak after changes. Target is now **<=5%** paired
   alternating median overhead for each Win7 throughput workload, with CIs.
   Measure percent contributions; do not claim a floor without experiments.
8. Run final nix lint/workspace/package gates and vm-smoke (46/46 per guest,
   unchanged goldens); record every artifact delta and DLL-size experiments.
   Create `build/b8/overview.png` (not created yet), complete the metrics table,
   clean own tasks/processes, and leave changes uncommitted for review.

Pause cleanup completed: the host seam runner was terminated; Voyager7B8Seam
is absent from both guests. Win10 PowerShell reports `B8_REMAINING=0`. Win7's
SYSTEM PowerShell failed to start (exit -2146232797), so a cmd/WMI script
terminated its B8 executables and checked the full process inventory: no B8
executable or seam wrapper remained. Evidence: `build/b8/win7-cleanup-wmi.txt`
and `build/b8/win10-cleanup-pause-final.txt`. Both owner console sessions remain
Active. Guest directories were retained. No owner installation, windows, desktop
files or approved goldens were changed. `git diff --check` passes.

## B8 results (in progress; acceptance remains open)

Resumption confirmed both interactive desktops with QEMU captures
`build/b8/resume-{win7,win10}.png`; no login/reset was performed.
Authoritative cursor queries now use a distinct protocol-v6 CursorQuery record
(kind 5), independent of later mode changes. Query response waiting has a single
one-second deadline; timeout returns FALSE/ERROR_TIMEOUT (1460), broken transport
returns FALSE/ERROR_BROKEN_PIPE (109), and neither returns stale native coordinates.
The terminal model starts at viewport size and resizes only on geometry changes,
including resize commands during VT ownership.

The new `v7-hook` b8_query development helper uses parent/child injected writes
and checks both GetConsoleScreenBufferInfo and Ex after every ordered write.
Initial console-helper trials passed on Win7 and Win10 (`win7-query-probe2.log`,
`win10-query-probe.log`, query exit=0). A GUI-attachment variant reproduced
ERROR_INVALID_PARAMETER (87) with the pre-fix DLL (`win7-query-gui-red.log`) and
passed after attachment preservation (`win7-query-attach.log`,
`win10-query-gui-attach.log`). Successful AttachConsole retains the hook only if
GetConsoleProcessList contains this session's listener; unrelated transitions
still disable observation. DLL ACK evidence: `win7-query-attach.agent.hook`.

Win7's native cell oracle passed 24 stages, including PowerShell exit/typing,
Clear-Host, cls, buffer resize, viewport moves, Ctrl+C, Esc and 100x30 resize;
`win7-query-v6.snapshot.report` and `.agent` record exit 0. The Win10 native oracle
fails on the first VT-owned burst (`win10-query-telemetry.snapshot.cursor`): native
conhost is deliberately not updated by suppressed VT, so this comparison cannot
validate VT-owned cells. It is not a passing Win10 seam claim.

Visible Win7 startup title is C:\v7\b8 before typing; cd /d C:\Windows changes it
to C:\Windows. Theme startup pixels are #282c34 and color 1F is #81a2be.
`win7-report.txt`, `win7-hook-{startup,cwd,colour,exit,clear,cls}.png` contain the
captures. The first two +boo attempts still reported unsupported VT. The second
failure exposed DISABLE_NEWLINE_AUTO_RETURN (8) being passed to Win7 even though
VT bit 4 was virtualized. Both flags are now virtualized together for VT output;
input flags retain native behavior. Atomic shared publication and portable mode
coverage were added. This fix still requires the subsequent visible rerun.

Intermediate gates: `lint-helper.txt` and `lint-attach.txt` passed; workspace
`tests-query-v6.txt` passed. These precede subsequent delayed-wrap edits and are
not the final gates. No goldens were changed. Legacy trusted acquisition and all
performance targets remain unfinished; no new latency/throughput/CPU claim is
made by these correctness probes. All filenames above are under build/b8/.

Subsequent Win7 +boo rerun passes visually at **129x50** (`win7-boo.vt.txt`,
`size 129 50`, alternate screen 1). `overview.png` is the actual Voyager7 window
capture with the running animation, not a composite or mockup.
`win7-boo-wrap.log` records the task and its cleanup. `lint-wrap-final.txt` passes.
Standalone cache first-use/reuse/corrupt/preexisting/restored trial completed on
Win7 (`win7-cache.log`, `win7-cache-report.txt`): first/reuse/restored received
injection ACK; reuse preserved the DLL timestamp; corrupted four-byte DLL was
rejected with CRC error 23 and left unchanged; an empty preexisting directory
with a sentinel was rejected with file-not-found 2, with neither sentinel change
nor DLL creation. The PowerShell 2 Process.ExitCode property was blank in this
first report; subsequent harness assertions read the helper's explicit query
result file instead. Reparse-point rejection is being added before the hostile
junction test; the original extraction code followed such paths.

Both guests pass the strengthened cache suite, including a preexisting junction
pointing only into our own C:\v7\b8 test tree: hash mismatch => 23, empty existing
cache => 2, junction => access denied 5; none rewrites existing content or writes
through the junction. Restoring a freshly created cache succeeds; its DACL is
protected. Reports: `win7-cache-reparse.log`, `win10-cache-reparse2.log` and the
corresponding `*-cache-report.txt`. On Win10 the unhooked fallback helper also
succeeds through native VT, so the failure-path assertion uses injection status,
not an assumed helper failure. On Win7 fallback helper returns 87 as expected.

The first presented-frame measurements post WM_CHAR into our own Voyager7 window
and detect the resulting glyph by desktop CopyFromScreen readback. The harness
hides the cursor using its config and asserts a pixel-identical no-input control
before every key. No timeBeginPeriod request is made by the harness. Thus the
measurement ends after displayed pixels change, including capture/detection cost;
it is not timing GPU submission alone or physical keyboard hardware. WARP, n=21
per shell. Bootstrap median CIs use 10,000 resamples, seed 811.

|Win7 variant|Shell|Median ms|p95 ms|95% median CI ms|n|
|---|---|---:|---:|---|---:|
|Before echo retry|cmd|34.595|43.178|[30.446,36.451]|21|
|Before echo retry|PowerShell 2|31.941|47.313|[28.797,41.739]|21|
|Bounded 3 ms echo retry|cmd|31.945|43.410|[30.308,36.149]|21|
|Bounded 3 ms echo retry|PowerShell 2|15.812|37.760|[13.461,26.598]|21|

Neither variant establishes the whole requested latency target. Baseline raw data,
script and exact executable: `latency-baseline/`; retry raw data:
`win7-latency-{cmd,powershell}.csv`, `win7-presented-input-sample-summary.json`.

Full-UI throughput baseline completed 21 alternating plain/hook pairs for each
workload with equal 80x24 / 2048-row consoles, cursor at the bottom before timing.
The helper measures CreateProcess through child exit; type is exactly 1,000,000
bytes, dir /s uses 1000 files in 10 directories, and the small-line workload is
25,000 WriteFile calls of 30 bytes. Initialization/reset and the 100 ms drain pause
are outside wall timing. UI/agent CPU deltas include input, setup and drain; CPU
accounting is quantized in 15.625 ms ticks. CIs resample whole paired blocks.

|Win7 baseline workload|Plain wall median ms|UI/hook wall median ms|Paired median overhead %|95% overhead CI %|Agent CPU median ms|UI CPU median ms|n pairs|
|---|---:|---:|---:|---|---:|---:|---:|
|type 1 MB|1717.214|4039.615|138.584|[127.955,143.450]|328.125|718.750|21|
|dir /s|258.008|648.557|160.350|[145.491,167.588]|46.875|531.250|21|
|small lines|1139.740|2409.136|110.345|[104.801,113.303]|187.500|187.500|21|

This is a failing baseline, before acquisition/wake coalescing, not acceptance or
a physical floor. `throughput-baseline/` preserves CSV, scripts, helpers, exact app,
hashes and bootstrap analysis. `analyse.py` reproduces the tables. The first
uncontrolled-geometry pilot is excluded. The baseline helper's GetWindowThreadProcessId
process-output parameter identifies the console proxy/client on Win7; its column
labelled conhost CPU is therefore invalid and must not be interpreted as conhost
CPU. Agent CPU is independently sampled from its actual process. The helper is
corrected for subsequent trials to OpenThread + GetProcessIdOfThread, matching
the existing scraper diagnostic. No timing trial overlapped host compilation.

Owner clarification during resumption: **test inbox PowerShell 2 on Win7 and inbox
PowerShell 5.1 on Win10; do not install PS2 on Win10**. Record actual version output
from each guest. The new mixed-shell probe exposes PSReadLine's requirement for a
real Return virtual key: a VK=0 Unicode CR is inserted as ^M by PS5.1 instead of
executing the command. UTF-8 control input is being translated to native Return,
Esc, Backspace and Tab keys so the seam proves execution, not just cell agreement.

The activity-counter variant completed 21 pairs per Win7 workload:

|Variant|Workload|Paired median overhead %|95% CI %|Agent CPU median ms|UI CPU median ms|
|---|---|---:|---|---:|---:|
|Frame/wake coalescing|type|9.242|[6.993,10.585]|0.000|171.875|
|Frame/wake coalescing|dir|10.907|[2.298,13.288]|0.000|187.500|
|Frame/wake coalescing|lines|11.636|[10.667,14.999]|15.625|187.500|
|Atomic legacy activity|type|4.903|[3.194,7.978]|0.000|171.875|
|Atomic legacy activity|dir|8.111|[6.243,12.858]|0.000|203.125|
|Atomic legacy activity|lines|7.515|[5.046,9.225]|0.000|187.500|

These still do not meet all throughput targets. Exact app/helper/script/CSV and
bootstrap summaries are in `throughput-coalescing/` and `throughput-activity/`.
Known legacy activity now uses a single committed atomic packed tag/LF count with
a bounded pending count, falling back to the queue on contention/overflow. No
thread-local final flush is needed. The listener arms/rechecks both counters and
queue before idle waiting; VT/dirty/cwd/query ordering remains in the ring.
Adjacent queued LF records merge only for the same buffer/process and never across
VT/cwd/dirty/query records. This changes the mapped layout: wire version **7** rejects
the earlier v6 layout instead of silently reinterpreting its shared fields. Cursor
barriers retain the authoritative model and explicit timeout/error behavior.

Native line-edit echo requires a separate overlay during VT ownership. An ordered
begin barrier synchronizes its native cursor and captures a baseline; the final
barrier drains echo before later VT. Two portable Ghostty oracle tests prove that
unchanged native blanks preserve a truecolor VT prompt and that native echo scrolling
retains VT history. `echo-overlay-{red,green}.txt` record the regression loop.
The first Win10 visible run still fails after PS exit; this is not accepted, and
native cursor/grid APIs plus ownership handoff remain under investigation.

For trusted legacy prediction, `layout-probe.c` uses a disposable hidden native
console, with no hook. `win7-layout.csv` contains 448 cursor/scroll observations
across output modes, controls and right-edge/buffer-bottom cases. Native LF resets
the column; processed TAB wraps independently of ENABLE_WRAP_AT_EOL_OUTPUT. The
no-wrap modes exhibit call-batch-dependent cursor behavior and are explicitly
rejected by the trusted predictor. All 224 wrapped-mode cases match the portable
model; unsupported modes/widths reject prediction. The model is **not yet wired**
into producer acquisition/backpressure; scrollback acceptance remains open.

#### Native metadata and shell transition follow-up

The owner clarified the shell matrix: Windows 7 inbox PowerShell **2.0** and
Windows 10 inbox PowerShell **5.1.19041.6456**. No PowerShell 2 installation on
Windows 10. The interactive probes wrote their versions from inside the nested
shell (`build/b8/{win7,win10}-powershell-version.txt`).

`controls.exe` (SHA-256
`43040f3b35cc60dfbe6a73f0c1fbae745c6509523280d13af0c38a12121e7a3a`)
executes the PowerShell command/version marker, exits to the parent cmd, and
restores the cursor after typed text followed by Esc on both guests. Raw reports:
`build/b8/{win7,win10}-controls.snapshot*`. This iteration still leaves stale VT
text beneath a native `cls`; it is **not** a full seam pass. The earlier probe
used virtual-key zero for CR and could insert literal `^M` in PSReadLine. Enter,
Esc, Tab and Backspace now carry their native virtual keys/scans; the older Win10
shell run cannot establish successful PowerShell command execution.

Native cursor position, cursor visibility/size, and text attributes now enter the
ordered VT stream. VT-to-native mode transitions copy the model's visible cells,
cursor and pen into conhost before acknowledging the setter. The mode transition
and controls extend the query/barrier protocol; the shared layout version is now
8, rejecting incompatible DLL/listener mappings. Queries return explicit errors
instead of stale native cursor metadata when the integrated listener fails.

Sources used for our own adapters: Microsoft
[SetConsoleMode](https://learn.microsoft.com/en-us/windows/console/setconsolemode),
[SetConsoleCursorPosition](https://learn.microsoft.com/en-us/windows/console/setconsolecursorposition),
[SetConsoleCursorInfo](https://learn.microsoft.com/en-us/windows/console/setconsolecursorinfo),
and [SetConsoleTextAttribute](https://learn.microsoft.com/en-us/windows/console/setconsoletextattribute).
The native Win10 layout probe (`build/b8/layout-vt.c`,
`build/b8/win10-layout-vt.csv`) also distinguishes LF behavior at mode 7 versus
15: from column 5, LF ends at column 0 versus 5 respectively. The agent now models
that output-mode distinction with ANSI newline mode. Native VT mode 7 already
keeps the cursor at the last column after the final printable at the margin;
forcing an immediate CRLF there would disagree with the measured inbox conhost.

The explicit fill implementation has a portable test for clearing stale native
blanks, restoring the logical cursor/wrap/pen, preserving RGB under character-only
fills and preserving untouched RGB under attribute fills
(`build/b8/grid-tests.txt`). Guest validation of that next package remains open.

The stricter mixed-shell probe now asserts actual screen rows and cursor-line
content, waits up to eight seconds for each condition, and verifies a clean parent
shell exit. `scroll.exe` passes all nine stages on **both** guests:
`build/b8/{win7,win10}-scroll.snapshot`, `*.snapshot.stage-*.txt` and
`{win7,win10}-mixed-scroll.log`. The Windows 10 trace proves cmd clears via a
`ScrollConsoleScreenBufferW` copy/fill (`win10-scroll.hook-trace`, kind 14), with
source `(0,0)..(80,2048)`, destination `(0,-2048)` and blank/default-attribute fill.
The adapter follows Microsoft's documented
[copy, clipping and fill semantics](https://learn.microsoft.com/en-us/windows/console/scrollconsolescreenbuffer).
Portable tests verify full-buffer clear and clipped in-viewport copies while
retaining RGB and the logical cursor (`scroll-grid-green.txt`). Cross-viewport
source copies still need a complete fallback before general acceptance.

The extended two-process query helper now additionally checks mode-7 LF resetting
column, mode-15 LF preserving column, native cursor setters and native attributes.
Both guests return query exit 0 with the fast-call package:
`build/b8/{win7,win10}-query-fast-call.log`, `*-fast-call.snapshot`.
Its standalone SHA-256 is
`c5e0c45445bf0ba6fb54210c5a48fe9f81dc60b7b7aed3c418908f54af4bca5b`.
The shared API-call lock uses the existing independently implemented CAS ownership
and Windows lifetime-mutex abandonment scheme. This change has not yet been
measured for overhead. Producer credit/acquisition integration remains open.

Native acquisition no longer unconditionally scans all 2048 backing-buffer rows
merely because the viewport reaches the end. It reads the explicit retained range;
full oracle snapshots still request row zero. Viewport projection is normalized
into preallocated screen-sized frames, keeping window origin independent of the
geometry epoch. The projection test checks nonzero native origins, cursor mapping,
invisibility outside the viewport, and wrong target dimensions
(`projection-green2.txt`). This latest acquisition refactor has not yet been guest
validated; earlier guest passes apply to the exact binaries listed above.

#### Abrupt-restart recovery verification

Fresh recovery gates pass: `lint-resumption.txt`, `tests-resumption.txt`, and
`package-resumption.txt`. No old package process survived. Fresh standalone is
4,555,308 bytes, SHA-256
`ef646e949f588035b223f9cf6b8adafced97b3543ed232705880d4a9d982c222`;
DLL is 156,160 bytes. The interrupted query edit compiles. Both guests report
Active sessions; captures are `resumption-{win7,win10}.ppm` (PNG contents).
Fresh Win7 two-process query and nine-stage cmd/PS/exit/typing/Esc/cls pass:
`win7-query-resumption.log`, `win7-mixed-resumption.log` and
`win7-resumption{,-mixed}.*`. Fresh Win10 fails initial agent acquisition with
error 87 before its first frame (`win10-query-resumption.log`,
`win10-mixed-resumption.log`); investigation ongoing. These are correctness
results, not new performance acceptance. All evidence filenames are under build/b8.


#### B8 takeover handoff — latest verified state

Owner requested handoff to another agent. Work remains incomplete; full acceptance
is not claimed. Detailed resume report: `build/b8/B8-HANDOFF.md`. All changes remain
uncommitted in the main checkout.

The current `credit.exe` (standalone SHA-256
`ef646e949f588035b223f9cf6b8adafced97b3543ed232705880d4a9d982c222`)
passes the real Win7 ordered burst: **3000/3000 unique lines in order, zero missing**.
Evidence: `win7-credit-burst-analysis.json`, `win7-credit.snapshot.burst`,
`win7-burst-credit.log`; DLL ACK in `win7-credit.agent.hook`. The headless input
probe median is **1.447ms,n=21 to VT bytes**, not presented frames.

Current lint, workspace tests (**364 passed,0 failed**) and package/import checks
pass (`lint-credit-enabled.txt`, `tests-credit.txt`, `package-credit.txt`). B8
vm-smoke has not run. Current sizes: DLL156160, standalone4555308, zip14224789,
installer14356019 bytes. The full conhost oracle, dir/resize losslessness, current
presented-frame latency/throughput, idle CPU, installer guest validation, Win10
ConPTY comparison and final seam/fault/soak matrix remain open.

Recovery follow-up: error87 on Win10 was its native 80x9001 startup buffer,
rejected by Snapshot's old4096-row bound although within the1048576-cell cap.
The row bound now follows signed Console API coordinates (32767); the cell cap
remains. A projection regression covers80x9001 and rejects over-budget buffers.
`rowlimit.exe` passes Win10 two-process queries and all nine strict mixed-shell
stages (`win10-query-rowlimit.log`, `win10-mixed-rowlimit.log`). Win7's fresh
credit-equivalent full native-cell oracle passes24 stages including Clear-Host,
PowerShell exit/typing, buffer/window movement, Ctrl+C, Esc,100x30 resize and
exit0 (`win7-resumption-seam.snapshot.report`). Temporary acquisition diagnostics
identified the native dimensions and have been removed from source. VERSION11
and the authoritative B8-HANDOFF.md were confirmed.

Current clean row-limit package (standalone SHA256
`f67d63dc1f12877a8baaddffbcf32d006b77722e43b7b02db5f3b429daaa4b2e`)
was measured in21 alternating Win7 pairs per workload, without host compilation.
The trusted credit build regresses throughput: type +17.044% CI[15.470,19.321],
dir +23.430% [14.089,32.085], small lines +130.298% [118.525,142.133]. Agent CPU
median0 recorded ms (coarse accounting); UI78.125/62.500/156.250ms respectively.
Raw CSV/script/executable: `win7-recovery-bench.csv`, `bench-recovery.*`,
`recovery.exe`; bootstrap outputs `win7-recovery-summary.{json,md}`. These fail
acceptance and are an optimization baseline. `win7-rowlimit-burst-analysis.json`
independently verifies3000/3000 unique ordered lines with zero missing.

Current row-limit presented-frame measurements (same no-input-control pixel
harness,21 trials/shell): cmd18.6234ms CI[14.3442,23.5462]; PowerShell2
20.0967ms [14.4707,31.8993]. Both median targets fail; raw files are
`win7-recovery-latency-*.csv`, summary `win7-recovery-latency-summary.json`.
The next variant removes forced producer blocking on ordinary poll contention;
credit exhaustion still stops writers before retained rows can be overwritten.
Off-viewport native scroll copies now publish bounded row patches, while
in-viewport copies retain model RGB. Native control fills normalize to blanks,
matching the scraper's CHAR_INFO conversion. Layout VERSION12 adds NativeCells16;
query5 retains v6 ordering/failure semantics. Portable patch/control tests pass;
guest validation and performance are pending for this variant.

Native offscreen-source smoke on Win7 now proves literal PATCH copied from
native row100 into terminal row10, with query exit0 and ordered records14/16
(`win7-query-nativecopy2.log`, `win7-nativecopy.hook-trace`,
`win7-nativecopy.snapshot`). The clip-null test uses the complete native buffer;
a prior source-outside-clip test returned blanks natively and was unsuitable for
the intended copy assertion. The history trace narrowed error13 to shrink during
the resize storm, after the dir oracle: native cursor54 was left below the
shrunk viewport25..48. The next output moved the window23 rows after17 actual row
advances. Resize now keeps a previously visible cursor inside its new viewport;
manual window views with an already-outside cursor are preserved. Portable
`shrinking_viewport` test and lint pass; new guest storm rerun pending.

#### Owner-action blocker — Win10 antivirus quarantine

Further Win10 validation is blocked by Defender. Events1116/1117 report
`Behavior:Win32/DefenseEvasion.A!ml`, real-time protection, successful Quarantine
(error0x00000000) of `C:\v7\b8\nativecopy.exe`, detection2026-11-11T17:53:33Z.
The reported initiating process is QEMU guest agent running as SYSTEM. Repeated
transfers produce quarantine; subsequent certutil/CLI checks confirm the file is
absent. Evidence: `win10-defender-check.txt`, `win10-quarantine-summary.json`,
`win10-nativecopy-{version,hash}.txt`. No antivirus policy, exclusions or quarantine
state was changed. Owner must resolve the quarantine before further Win10 work;
no alternate transfer route or renamed executable was attempted after confirmation.

The Win7 resize-origin correction passes the visible native-cell oracles for
`dir /s` and30 resizes, exit0 (`win7-history-resizefix.log`,
`win7-resizefix.snapshot.report`). Dir history contains all1000 file entries,
each of100 basenames10 times (`win7-resizefix-dir-analysis.json`). However the
resize storm preserves3000 unique numbered lines with **213 duplicates** (3213
total), so lossless resize acceptance still FAILS. Raw dump and independent
analysis: `win7-resizefix.snapshot.storm`, `win7-resizefix-storm-analysis.json`.
The ordinary3000-line burst without resizing remains exactly ordered and unique.
The next investigation must distinguish Ghostty shrink/reflow scrollback effects
from native viewport history emitted after a geometry epoch; no floor is claimed.
The opportunistic-poll performance variant is implemented but UNMEASURED.

Recovery stopping gates: `lint-blocker-final.txt` PASS; `tests-blocker-final.txt`
**367 passed,0 failed**; `package-blocker-final.txt` PASS (including Win7 import
and kernel32-only DLL gates). vm-smoke is NOT RUN: Win10 quarantine prevents a
complete acceptance run; approved goldens are unchanged. Fresh final package:
standalone4,562,476bytes (SHA256
`cba75ebef6141bdcdaaf6c2bb71cc09b4dd083e0146cb938f56d25aea0a909a5`),
DLL158,208, zip14,230,485, installer14,362,196bytes. Full artifact sizes/deltas/
hashes: `recovery-final-sizes.json`. This final package has not been performance
measured. Guest cleanup confirms **zero B8-owned processes on both guests** and
Active owner sessions (`recovery-cleanup.json`, `.log`). No source commits,
branches, pushes, owner installation changes or golden approvals were made.

Complete recovery handoff with per-target verdicts, precise binaries, script
cautions and next steps: `build/b8/B8-RECOVERY-HANDOFF.md`. Work remains blocked
on owner resolution of Win10 Defender quarantine, not complete or performance
accepted. No host builds or guest drivers remain running.

#### Continued Win7 work while Win10 security review is pending

Coordinator clarified that only Win10 tasks are deferred. Win7 work resumes with
an n=21 alternating sweep of the opportunistic-poll package (standalone SHA256
`cba75ebef6141bdcdaaf6c2bb71cc09b4dd083e0146cb938f56d25aea0a909a5`).
Evidence will be retained in `build/b8/perf-opportunistic/`.

Correction to the Defender description: **nativecopy.exe is the full packaged
Voyager7 standalone under a test filename**, not the small b8_query.exe helper.
Its SHA256 `0e3a4ade5c169e0a99807e91df4b1ba0b0dc2fe03d33fd1e2bc17ea1b98332c9`
matches that package. Detection events attribute it to QEMU-ga as SYSTEM with
execution state Suspended; there was no nativecopy agent log on the failed
Win10 runs. This supports transfer/pre-launch detection, but does **not** prove
that injection caused it. The same package previously passed Win10 as
opportunistic.exe. Earlier saved events also identify full test app echo.exe
as Behavior/Trojan detection during execution. No new Win10 execution or
security-policy change is made pending coordinator/owner resolution.

Opportunistic-poll Win7 sweep complete:21 alternating pairs per workload,
no host compilation during timing. Paired median overhead: type **+15.175%**
CI[12.630,17.069], dir **+28.268%** [21.780,36.709], small lines **+50.986%**
[39.289,55.756]. Wall medians plain/hook:1905.717/2196.040ms,
274.971/360.180ms,1284.064/1924.787ms respectively. Agent CPU median0 recordedms;
UI78.125/62.500/109.375ms. The small-line regression is reduced, but all three
still fail5%. Raw CSV, logs and bootstrap output: `perf-opportunistic/`.
Opt-in per-session profiling is being added for native-call counts/time,
planning/commit time, call-lock contention/time, credit waits and acquisition;
normal builds compile recording out. Shared wire layout advances to13 for the
added bounded counter block; query semantics remain unchanged.

The profiling build uses shared relaxed-atomic counters (20 slots) and QPC timing
only behind Cargo feature `v7-hook/profiling`. It will measure7 diagnostic pairs
before another uninstrumented21-pair acceptance sweep. Counts include original
legacy API invocations, actual native calls/units, local and shared lock
contention, credit exhaustion, untrusted layouts, and agent acquisitions. Timed
components overlap (agent acquisition and producer waiting), so they must not
be summed as independent wall-time contributions.

Seven-pair profiling baseline (`perf-profile/profile-summary.json`): small lines
make25000 API calls/25017 native writes, with median352.587ms in17 credit waits,
49.649ms acquiring the call lock and100.859ms inside44 agent acquisitions.
Type makes13672 short native writes (1MB total), with zero median credit
exhaustions: the4096-unit chunk limit is not its dominant cost. Dir has2 credit/
initialization waits totaling47.186ms, versus110.604ms in native writes. These
are instrumented diagnostic timings, not acceptance numbers. The profile exposed
coalesced wakeups for blocking records: the new variant always signals for
CursorQuery/Echo/OutputMode/LegacyAcquire, while ordinary output stays coalesced.
A portable test covers which record kinds require that wake. Before/after
profiling is in progress, with no concurrent host compilation during VM timing.

Coordinator reports owner-approved Win10 exclusion C:\v7 is now installed,
RealTimeProtectionEnabled remains true. Win10 tests are unblocked. Keep all
ordinary test binaries under C:\v7\b8 and re-push quarantined files. Owner also
explicitly authorizes one packaged-executable injection check outside that
exclusion, under the test user's TEMP\v7-defcheck, with cleanup afterward.
No security setting changes are authorized or needed from this implementation.

Urgent-wake profiling confirms the timer-wait diagnosis (7 pairs per workload):
median credit wait time falls type47.166->1.143ms, dir47.186->1.040ms,
small lines352.587->58.393ms. Small-line acquisitions36, shared lock contention21
and native calls25015 for25000 writes remain. Raw before/after counters:
`perf-profile/` and `perf-urgent/`; these instrumented numbers are not throughput
acceptance. A normal package/21-pair sweep is next.

Outside-exclusion packaged-exe check completed on Win10 using packaged SHA256
`cba75ebef6141bdcdaaf6c2bb71cc09b4dd083e0146cb938f56d25aea0a909a5`.
The copied `%TEMP%\v7-defcheck-b8-<GUID>\voyager7.exe` remained present before
and after execution. Both the two-process query check and a second run launching
normal cmd.exe and PowerShell.exe passed (all9 mixed-shell assertions), with
injection ACK and exit0. Temporary directories were removed. No matching new
Defender events were returned by the timed query. Evidence: `defcheck-outside/`
and `defcheck-shell/`. This does not guarantee future Defender classifications;
it distinguishes the earlier QEMU-ga-associated quarantine from these successful
user-session copy/execution/injection runs without changing security settings.

While the urgent21-pair sweep runs, resize inspection found that Ghostty uses
wrap mode to enable primary-screen reflow. Scraper-painted fixed native rows
must not be reflowed again on width changes. A wrapper flag and a regression
covering repeated100/80-column repaints are staged, not yet compiled/guest
validated. ConPTY/ordinary terminal behavior keeps its default reflow policy.

Urgent-wakeup normal sweep (21 pairs): type+16.095% CI[12.223,18.185],
dir+16.552% [9.241,20.820], lines+20.475% [17.487,21.193]. Still FAIL.
Small-line UI CPU is390.625ms median, agent62.5ms. Evidence:
`perf-urgent-normal/`. A real repeated-row rendering regression test failed on
the prior Screen adapter, which repainted every VT-dirty row even when its final
cells were identical. The adapter now compares final text/style/width/rowflags;
initial capture and global color/screen changes still invalidate the surface.
All7 typed-screen tests pass (`identical-rows-{red,green}.txt`).
The native-grid resize regression also fails with reflow enabled and passes
with reflow disabled (`resize-grid-{red,green}.txt`). Guest validation is next;
no claim yet that the213 duplicate storm lines are fixed.

Win7 fixed-grid resize now passes the strict history assertion: **3000/3000
unique lines in exact order,0 duplicates,0 missing**, across30 alternating
100x30/80x24 resizes. `dir /s` preserves1000 file entries; both visible native
cell oracles pass and shell exits0. Evidence: `win7-history-painted.log`,
`win7-painted.snapshot.{dir,storm,report}`, `win7-painted.history-analysis.json`.
This supersedes the earlier213-duplicate resize result. Current package SHA256
`e9c24ef2ac8fefd4740ad256c1bebbfbc608b14d0829714ea58c10c981239dfe`.
All370 workspace tests pass (`tests-painted.txt`); lint passes
(`lint-painted-rows3.txt`). The Win10 version stops at a native-oracle mismatch
(expected blank vs model '1'); investigate VT ownership before interpreting
that oracle. It is not a passing Win10 history claim.
The no-redundant-paint throughput sweep is now running under `perf-painted/`.

Next acquisition candidate is staged while the painted-row sweep runs: bounded
row credit2047 (still clamped to backingRows-1) and64ms acquisition batching only
after a trusted batch advances at least one viewport. Small updates keep16ms;
input restores the short deadline and retains immediate echo sampling. VT stream
forwarding is unaffected. This is unmeasured and not yet selected as final policy.
The aim is to remove repeated native snapshot/renderer interference during bulk
output without losing history or delaying typed input.

Painted-row normal21-pair sweep is still above target: type+18.689%
CI[16.190,22.497],dir+14.850%[9.903,21.356],lines+20.963%[20.026,23.211].
UI CPU93.750/109.375/375.000ms,agent0/0/78.125ms. `perf-painted/` preserves
exact CSVs and bootstrap output. The next bulk variant includes64ms acquisition
batching for trusted bursts,2047-row bounded credit, ASCII REP compression,
and skipping irrelevant emoji-resolution scans. Lint and portable suites pass
(`lint-bulk.txt`, `tests-bulk.txt`); no guest/performance result claimed yet.

The bulk candidate (`e562b42061ea852947941c6976b25b0a3f52de3d6f7d8b0b09927b087cd6ed60`)
passes the Win7 ordered burst (3000 unique lines) and both native visible-cell
oracles. Its resize history has **3001 lines: line 1 appears twice**, with all
3000 unique values present. This supersedes any suggestion that the resize
problem is fully closed; the strict assertion remains a failure. Evidence:
`win7-bulk.history-analysis.json`, `win7-bulk.snapshot.{dir,storm,report}`.
The exact candidate's n=21 paired throughput sweep is running in `perf-bulk/`.
No host compilation or other guest work runs alongside the timed trials.

Staged source changes after this candidate: directory records can mark the
foreground console reader, allowing nested shells to take the tab cwd and the
parent to restore it on its next read; background directory changes remain
ignored. Protocol version 14 distinguishes that new flag. Shared lock entry and
exit are factored out of generic callbacks to reduce repeated DLL machine code.
These changes are not yet built or accepted by guest tests.

Bulk-candidate paired n=21 results: type +7.214% (95% bootstrap CI
[2.569,13.197]), dir +13.853% [9.964,26.861], small lines +17.412%
[12.860,23.194]. All remain above the 5% target. Agent CPU medians are
0/0/62.500ms, UI CPU 93.750/109.375/234.375ms. Raw trials, archived bytes,
and analysis are in `perf-bulk/`. The next profile adds process-injection time:
the throughput supervisor's wall interval includes creating/injecting the
workload child, so that cost must be measured rather than attributed to output.

Updated presented-frame harness (preallocated capture buffers, same full ROI and
stable no-input control) measures the bulk package at cmd **12.398ms** median,
95% CI [11.203,14.863], and Win7 PowerShell 2 **11.078ms**, CI [10.383,11.365],
n=21 each. Both medians meet 16.7ms. PowerShell trial 0 took 1142.612ms; this
first-input outlier needs a readiness-controlled rerun, not deletion from data.
`win7-clean-latency-{cmd,powershell}.csv`, `latency-clean-summary.json`.
The diagnostic stage run has 21 matched agent/UI samples per shell. Initial
breakdown uses an assumed 10MHz QPC frequency and is provisional until the next
harness records frequency explicitly. UI pipe stamps were absent on the scraper
branch; that instrumentation gap is now fixed in source.

Host regression reproduces the remaining height-shrink duplication: literal
styled blank rows count as text during VT shrink, although conhost removes them
below its new viewport. The native-grid resize path now erases only those
retiring rows before shrinking. `resize-height-red.txt` fails, and
`resize-height-green.txt` passes. A trace-enabled rerun of the unpatched bulk
binary happened to pass, confirming the single-line defect is timing-dependent.

Current source also gives the agent a viewport-only projection, leaving the full
chronological history stream for the UI; the 3000-line portable test compares
its final visible state and verifies its internal history remains empty. All
**375 workspace tests pass** (`tests-lean-workspace.txt`), lint passes
(`lint-lean2.txt`). The new package is building. Its hook DLL is **126464 bytes**,
down from 158208 (31744 bytes / 20.1%) after sharing lock entry/exit code.
Guest correctness and performance of these new bytes remain unverified.

The first lean guest run rejected the new foreground-cwd bit at the queue
validator and exited early (232); it is not a correctness/performance pass.
Both queue admission and consumption now validate the cwd-only bit, with a
round-trip test. Corrected package `68346cbb09770aba53d75314ed05651321c5e2769df1e62fa28a3dd6b8856830`
passes Win7 strict resize history: 3000 ordered, unique, zero missing/duplicates;
dir has all 1000 entries and both visible native oracles pass
(`win7-lean2-history.*`). DLL is 125952 bytes.

The explicit nested-cwd probe passes startup, root cmd cd, nested cmd, and
nested cmd cd. PowerShell 2 then displays `PS C:\Windows>` after cd while
its Win32 current directory and cwd notice remain `C:\v7\b8`; this is a real
virtual-PowerShell-directory seam (`win7-lean2-cwd.snapshot{,.terminal}`). A
bounded, in-process prompt setup is now staged for recognized interactive
PowerShell launches, including nested launches; command/script invocations
are left as supplied. It synchronizes the OS directory after the original
prompt, allowing the existing hook notice to carry the directory. No user
profile file is modified. This new setup is not compiled/tested yet.

An extended n=7 diagnostic profile is running in `perf-lean-profile/`, including
shared process-injection time/counts as well as per-call and acquisition stages.
No build or other guest workload runs alongside it. `vm-smoke` scratch paths
are moved under `C:\v7\b8\w15` to meet the Win10 exclusion/test-path rule;
no golden fixture is changed.

Combined initialization (load + GetProcAddress + initialize in one remote
ThreadProc) passes the Win7 mixed-writer test and the nine-stage nested-cwd
probe. Its own 46-byte x64 routine is saved/disassembled in
`initialize-code{.bin,-disassembly.txt}`. Shared layout is now version 15 for
a cached reader-ownership field; raw ReadConsoleInput callers are covered so
Win10 PSReadLine can claim cwd ownership without publishing on every keystroke.
This latest reader change still requires guest verification.

The extended n=7 profile measures child injection at 18.272ms for type,
17.572ms for dir, and 12.175ms for small lines. Acquisition totals are
37.335/4.596/56.781ms, with 33/6/18 acquisitions. These instrumented timings are
diagnostic, not acceptance throughput. Counter CSVs explicitly record a
10,000,000Hz QPC frequency on Win7, confirming the stage-trace time conversion.

Source inspection found linear export-name lookup issuing individual
ReadProcessMemory calls per character. It now binary-searches the sorted PE
export name pointer table and compares bounded blocks. The table ordering is
specified by [Microsoft's PE format](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format).
The remote-thread ordering follows the documented
[CreateRemoteThread initialization rules](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createremotethread).
The search build (`b409bb609aa4e752f7ae5c1ccdefffe51e29e192fbcce591af2b85d813f9f7a7`)
passes another strict Win7 history run (3000 ordered unique, 1000 directory
entries, both native visible oracles). No throughput claim yet.

Fast-profile n=7 after binary export lookup and combined initialization:
injection medians type 12.478ms, dir 13.347ms, lines 7.303ms. This improves
startup but is not a physical floor. Acquisition totals 34.048/4.117/48.339ms;
credit waits 1.082/1.153/26.277ms. Evidence `perf-fast-profile/`.
The normal fast binary (`27776e09686f14183c7a9e26123633d8e33e347dfb265127310ea128316ac0d3`,
DLL 135168 bytes) passes Win7 strict history and all nine nested cwd stages
on Win10, including the inbox PowerShell raw-input path. All 377 workspace
tests pass (`tests-fast.txt`), lint passes (`lint-reader.txt`). Its normal
n=21 paired throughput run is now in progress in `perf-fast/`, without
concurrent builds or other guest work.

Post-fast source changes staged during the frozen n=21 run (not yet compiled):
- Native acquisition now resets credit after copying the protected snapshot,
  releases the writer lock, then converts/sends VT from owned cells. Every
  acquisition caller drains that pending snapshot before proceeding.
- Diagnostic snapshots are taken after the producer pause, and the history
  probe checks all 30 intermediate 100x30/80x24 native grids.
- Queue and native-control lock entry/exit are shared non-generic functions.
- Optional injection profiling separates loader startup, export lookup,
  allocation/setup, initialization-thread wait, and readback; this uses local
  counters and does not change the shared wire layout.
- H8 guest scratch paths are under C:\v7\b8\h8; no fixtures/goldens were edited.
Next: finish `bench-fast.py` (currently running), analyze `perf-fast/`, then
compile/lint/test these staged changes before another guest run. Raw-width
oracle source `layout-widths.c` and its build script are prepared but not run.

The normal fast n=21 run still fails: type +9.308% CI[5.615,12.130],
dir +9.938% [5.905,17.016], lines +11.323% [8.896,15.350]. Agent CPU
medians 0/0/15.625ms; UI 109.375/93.750/250.000ms. `perf-fast/`.

Assembly inspection found a material per-call cost: legacy output took the
5128-byte Endpoint out of Runtime and restored it, causing three large memcpy
calls per WriteFile/WriteConsole call. It now borrows the endpoint in place;
query/fill/scroll/cursor/control interception does likewise. The byte-write
stack frame shrank from 10536 to 312 bytes and its memcpy count from 3 to 0
(`endpoint-copy-before.asm`, `endpoint-copy-after.asm`). This is not yet a
measured throughput result. Current candidate `borrowed` is building.

The expanded Win7 native layout probe captured 3584 mode/case/position tests at
40,79,80,81,100,128,256,512 columns. All 1792 wrapped-mode cases match the Rust
layout predictor. Six narrower requested buffer widths (2,3,4,7,8,9) returned
native error87 in this guest setup. No-wrap remains deliberately untrusted:
its native cursor result is call-batch dependent (e.g. 40 chars at width40
leave the starting column, while a one-character call at the last column
stays there), so per-character prediction is not sound. Added the captured
fixture and a Rust regression; raw probe/source is `layout-widths.*`.

Borrowed-endpoint normal n=21 throughput: type +3.772% CI[0.773,6.778], dir +6.240% [2.364,14.214], lines +7.425% [5.681,13.233]. Agent CPU medians 0/0/15.625ms. Type median meets 5%; dir and lines remain open. Exact bytes/results: `build/b8/perf-borrowed/`. The H8 fault suite exposed a pre-existing local VT-mode reset bug after listener disconnect; successful native SetConsoleMode now also clears the retained local virtual mode. Explicit query-timeout/closed-listener fault tests added; guest verification in progress.

Borrowed profiling (7 pairs, instrumented timing rather than acceptance): small-lines credit wait median13.787ms, native transactions1674.258ms, 18 acquisitions33.918ms, no local-lock contention and 12 call-lock contentions. Directory child injection15.149ms (loader4.730ms, remote init9.301ms). Full counters `perf-borrowed-profile/summary.json`. Both info APIs reject missing responses with1460 (~1s each), closed transport109 (~2ms total), and invalid handle6 wins over transport failure. Win7 listener recovery passes after local-mode reset fix. Resize fault harness sees990/1001 LF notices despite full native accept counts; investigating, not weakening the count requirement. Streaming ASCII history encoder under local/guest validation.

Streaming ASCII history passes all30 intermediate Win7 native cell/cursor oracles, final3000/3000 ordered lines with no gaps/duplicates, and1000 directory entries (`win7-replay.snapshot.report`, `win7-replay.history-analysis.json`). Replaced per-departing-row top/bottom absolute cursor commands with chronological history+viewport replay; nonuniform/non-ASCII rows retain the existing path. IAT installation now holds the existing patch mutex across each module and restores each native page protection once after all adjacent slots, with per-slot CAS and full failure reporting. Microsoft contracts: [VirtualProtect](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualprotect), [SYSTEM_INFO](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/ns-sysinfoapi-system_info). The H8 missing notices were32 committed records left at shutdown: its consumer checked stop after a timed wait without rechecking the queue. Fixed the drain and restored exact3001records/1001LF/emptyqueue assertions.

IAT batching/streamed candidate: standalone4,547,116B SHA256350c119d9ab532b93eab8fef462b242d7715d093f0a4a6621a51a540c472fe2a; DLL123,904B SHA2561bffce3e77e97c96f2f0ab42839d2ef67f00f3515da3a711bc87ed7926e43abe. Both guests now pass the complete H8 fault suite: explicit query1460/109/native6, listener death recovery, resize3001records/1001LF/zeroqueued, concurrentVT4000records/8,194,000bytes/noerrors. Raw `win7-paged-fault.csv`, `win10-paged-fault.csv`. `lint-paged2.txt` passes; full workspace tests in progress before isolated n21 measurements. No goldens changed.

Current source gates: lint `lint-paged2.txt` PASS; workspace `tests-streamed.txt`378 tests PASS. Streamed candidate Win7 history all30 native resize/cursor oracles and3000 ordered rows/1000 directory entries PASS; fresh two-writer basic/Ex query probe PASS (`query-streamed-driver.log`, query exit0). Isolated normal n21 paired run `bench-streamed.py` currently running; no builds/other VM work during it. Prepared readiness-controlled latency, idle, ConPTY comparison (with native geometry assertion), and private SYSTEM-account installer payload/hash test. Final package/cache/overview/seam matrix/vm-smoke still pending.

## B8 results (final, 2026-11-15)

This section supersedes the in-progress B8 notes above. Build "a9": app
4,552,236 B (standalone-min, SHA-256 `7f8e1b18…70ef07`), hook DLL 110,080 B
(`73748fb5…17e3fd`, no_std x64, kernel32 only), Setup 14,368,038 B, zip
14,234,291 B. Evidence lives under `build/b8/final/<experiment>/`; the running
log is `build/b8/B8-CURRENT.md`. `build/b8/overview.png` shows the result.

### Acceptance table

| Target | Result | Evidence |
|---|---|---|
| Win7 `type` 1 MB within 5% of hidden conhost | **+4.5%** (95% CI [+3.4, +5.7], n=144, final build); +3.5% [+2.3, +4.8] pooled n=144 | `h4-a9`, `h5-a9`, `h6-a9`, `pool.py` |
| Win7 `dir /s` within 5% | **+4.5%** ([+2.5, +6.6], n=144, final build); +6.2% [+4.3, +7.8] pooled n=144 with two earlier builds | same |
| Win7 small lines within 5% | **+2.9%** ([+2.0, +4.1], n=144, final build); +3.1% [+1.2, +4.9] pooled n=144 | same |
| Keypress to presented frame ≤ 16.7 ms, cmd | median 9.5 ms [9.3, 9.9], p95 12.1, max 13.6, 0/63 over | `lat-a9/win7` |
| Same, PowerShell 2 | median 10.0 ms [9.6, 10.6], p95 12.4, max 21.5, 1/63 over | `lat-a9/win7` |
| Tab title follows `cd` (startup, nested cmd, nested PowerShell, exits) | 9/9 stages on Win7 and on Win10 | `title-a8`, `title-a9` |
| DLL in installer and zip; standalone cache | byte-identical DLL in zip, Setup payload and exe overlay; cache 4/4 stages on both guests | `package-a9.txt`, `cache-a8` |
| `+boo` | exact artwork frames, centred, animation advances, primary screen restored, both guests | `a8/*-boo.*` |
| Idle CPU at a cmd prompt, 60 s | by cycle count: agent 23 ms (Win7) / 27 ms (Win10), UI 213 / 284 ms, i.e. 0.04% and 0.4–0.5% of one core; the tick-sampled process times read 0 | `idlex-a9`, `idle-a9` |
| Oracle matrix (cwd, seam, mixed, query, history, boo, large) | all exit 0 on both guests; history 3000/3000 ordered, 0 duplicates; dir 1000/1000 | `a8-win7-oracles.txt`, `a8-win10-oracles.txt` |
| Gates | lint 0, 388 tests pass, package 0, vm-smoke 46/46 fixtures per guest with unchanged goldens | `lint-a9.txt`, `tests-a9.txt`, `package-a9.txt`, `vmsmoke-a9.txt` |

The three throughput point estimates are inside 5%. The confidence interval is
fully inside only for small lines; for `type` and `dir /s` its upper end is 5.7%
and 6.6%, so those two are met on the estimate but not yet shown beyond noise.
The three final-build runs gave type +3.6 / +6.2 / +4.1, dir +4.9 / +4.3 / +3.3,
lines +4.4 / +2.9 / +1.7.

Throughput is the order-balanced paired median of (hooked terminal ÷ plain
hidden conhost − 1), measured from `CreateProcess` to child exit by
`runner.exe`, at normal priority, on AC, with the host checked quiet before each
session. An A/A run (plain against plain) gives about ±2% at n=21, so single
runs of 16–24 pairs cannot separate one point; several conclusions drawn from
such runs earlier in B8 did not replicate.

### Where the remaining overhead is

Exact CPU per trial (`QueryProcessCycleTime`; `GetProcessTimes` is sampled at the
15.6 ms tick and under-reported the UI eightfold):

| | agent | UI, window visible | UI, window minimised |
|---|---:|---:|---:|
| `type` 1 MB (1.9 s) | 16–20 ms | 460–640 ms | 89 ms |
| `dir /s` (0.28 s) | 5 ms | 150–165 ms | 24 ms |
| lines (1.25 s) | 15–17 ms | 210–220 ms | 98 ms |

With the window minimised the whole pipeline (hook, agent, pipe, VT parse) costs
+2.9% / +1.8% / +3.9% (`m1-vis-min`, n=32). The rest is drawing: the guest has no
Direct3D 11 hardware, so every frame is rasterised by WARP on the other virtual
CPUs, about 18 ms of CPU per frame for uniform rows and about 40 ms when every
row is different (`dir`). `dir /s` also pays a fixed +3.2–3.6 ms per injected
process (null workload, `x3-title`), which is 1.2 points of a 275 ms run; a
queued APC instead of a remote thread would remove about 2.4 ms of it
(`injectcost/`) and is the obvious next step.

Things that were measured and do **not** help, so are not in the tree: a UI
priority yield during floods; a longer agent frame interval (64 → 96/128/250 ms
leaves the presented frame count about the same and `d1-frame250` shows no
gain); pinning the UI to one virtual CPU (WARP then spins: 836 ms instead of
70 ms); creating the UI under a one-CPU mask; waking the UI once per burst.

The host matters too: with two unrelated busy-loop processes on other host
cores the *plain* baseline alone slows by 5.7% / 2.8% / 11.6% (`t1-host2`), and
the laptop's core frequency falls from 3561 MHz with one busy core to 3190 MHz
with four. Runs taken on battery, or while another build was running, are
marked void in the log and are not quoted.

### Win10: scraper path against inbox ConPTY

Same harness, same machine, WARP (`k1-conpty`, n=12; host was busy, so read the
ratios): plain conhost 1705 / 272 / 1399 ms; Voyager7 scraper + hook 1621 / 248 /
1485 ms; Voyager7 on inbox ConPTY (19041) 19763 / 782 / 8466 ms. On ConPTY the UI
spends 35.7 s of CPU per 1 MB `type` because every chunk becomes a frame.

### Defects found and fixed during validation

- Nested shells showed the launch command as the tab title (5/9 stages); now 9/9.
- A console window larger than `GetLargestConsoleWindowSize` killed the tab;
  `scraper_fit.rs` shrinks the hidden console's font instead.
- Win10's 9001-row startup buffer exceeded the cell limit at more than 116 columns.
- Win10 scraper, intermittent (5 of 7 runs): a resize while cmd sat at its prompt
  repainted text conhost had echoed earlier over VT-owned output. The baseline
  is now re-read after such a resize (`rebase_echo`); 6/6 and the full matrix pass.
- On a machine with no Direct3D 11 hardware the app said "Graphics driver
  reset". No device is lost there (`gpu-default`, `gpu-warp`: zero device
  recreations at startup, after resizes, a large-window fit and a flood); the
  app simply starts on WARP. It now says "Software rendering — No Direct3D 11
  graphics hardware was found" and keeps the reset wording for a real loss.
  That branch could not be exercised: neither guest has a hardware device.

### Notes on the evidence

- Every throughput and latency number here was measured with `--warp`, i.e. on
  the software renderer from the first frame, with no switch mid-run. The
  vm-smoke goldens are text snapshots, not approved pixel images. B9 separately
  compares a9 and candidate offscreen WARP renders byte for byte.
- `overview.png`: the Win7 panels are real window captures. The Win10 `+boo`
  panel is a rendering of the terminal dump from the in-app oracle, because
  `Graphics.CopyFromScreen` of the Win10 window returns a white rectangle (seen
  in B7D too; the cause has not been established). The dump is what the oracle
  compares cell by cell against the artwork.
- The earlier 1.14 s PowerShell 2 latency outlier was trial 0 of a harness that
  slept a fixed time before the first key. It did not recur in 63 + 16 trials.
  Without the readiness step the first key of a session takes 19–21 ms, and the
  stage stamps place the extra 11 ms in the UI's first use of a glyph, after
  the agent has delivered (`lat-a9-noready`). A full second is consistent with
  the key being posted before PowerShell 2 reached its first console read; that
  reading is not proven.

## B9 results (2026-11-18)

Goal: on Win7, the whole 95% confidence interval for overhead against plain
hidden conhost below +5% for `type` 1 MB and `dir /s`, with no regression in
small lines, latency (≤ 16.7 ms keypress to frame) or correctness. Frozen build
"b3": standalone app 4,569,132 B, SHA-256 `e5f2fdb2…1190`; hook DLL 114,176 B,
`3aedc809…b784` (no_std x64, kernel32 only). Evidence is under `build/b9/`; the
running log is `build/b9/B9-CURRENT.md`.

**Result: the target is not met.** All three point estimates are below +5%,
but the upper ends of the intervals are 5.06% (`type`), 5.71% (`dir /s`) and
5.44% (small lines). b3 is clearly faster than a9 for `type` and shows no
regression for small lines when both builds are measured on the same harness.

### What changed

- **Injection by queued APC.** A new child shell is started suspended and we
  queue a user APC to it. That APC is our own small no-import callback. It
  waits until the loader has mapped kernel32. The parent then verifies kernel32
  and resolves its exports, and only after that lets the hook initialise. This
  replaces the old remote thread for descendants. A caller that asks for
  `CREATE_SUSPENDED` itself still gets the remote-thread route. 32-bit (WOW64)
  children are still skipped. Measured on a null child, this saves 0.26 ms
  (95% CI [0.005, 0.61] ms, n=96). That is far less than the 2.4 ms that a bare
  APC probe suggested in B8, because the full verified handshake has costs of
  its own.
- **Cheaper WARP drawing.** No shader output or glyph order changed.
  - Runs of cell backgrounds equal to the full backdrop are dropped.
  - The backdrop quad is drawn with a clear instead of being shaded.
  - Unchanged regions keep their pixels. Only damaged 32 px bands are redrawn,
    and only with the instances that touch them. Any doubt (resize, atlas
    change, device loss, translucent layers, extreme or non-finite geometry)
    falls back to a full redraw.
  - On WARP the quads are drawn as a plain triangle list with the original
    interpolation arithmetic, instead of instancing.
  - The WARP device is created with
    `D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS`, so it uses
    fewer worker threads.
  
  Hardware Direct3D keeps the old path.
- **Bug fix (stale pixels on repeated Present).** See below.

### Throughput

These are the predeclared estimates, computed by `pool.py`: the order-balanced
median of (hooked terminal ÷ plain hidden conhost − 1), with a within-order
bootstrap (10000 resamples, seed 811). Every session was a separate visible
WARP UI at normal priority. The host was checked quiet and on AC before each
session and on AC at its end. Every session passed its audit: 96 unique rows,
zero exits, hook present only in hooked trials, one window.

| Workload | b3, fixed study, n=576 (36 × 16) | a9 control, same harness, n=144 (9 × 16) | B8 historical a9, n=144 | Target met by b3? |
|---|---|---|---|---|
| `type` 1 MB | **+4.59%** [+3.90, +5.06] | +7.09% [+6.05, +8.33] | +4.5% [+3.4, +5.7] | **No**: upper end 5.06 |
| `dir /s` | **+4.54%** [+3.37, +5.71] | +5.99% [+3.69, +9.91] | +4.5% [+2.5, +6.6] | **No**: upper end 5.71 |
| small lines | **+4.93%** [+4.31, +5.44] | +5.30% [+3.98, +7.41] | +2.9% [+2.0, +4.1] | not a regression against a9 (see below) |

The a9 control is build a9 (`7f8e1b18…`, its original DLL `73748fb5…`). It ran
right after b3 with the same harness, guest paths, workloads, baseline and
estimator, and it was never pooled with b3. On today's harness and host, a9
itself measures 2.4–2.6 points worse than its B8 figures. So the gap between
b3's small-lines +4.93% and B8's +2.9% comes from the measurement conditions,
not from the code.

Secondary checks (not part of the predeclared verdict):
- **b3 minus a9, resampling whole sessions:**
  - `type` −2.5 points [−3.9, −1.4]. This is a real improvement.
  - `dir /s` −1.4 [−6.3, +1.7]. Not resolved.
  - small lines −0.4 [−2.6, +0.9]. No regression. The data rule out a small-lines
    regression larger than about 0.9 points.
  
  The two studies ran one after the other, not interleaved, so slow drift in
  the host could contribute to these differences (`b3-vs-a9c-difference.json`).
- **Session-level bootstrap.** Pairs within one UI session are not independent.
  Resampling whole sessions instead of single pairs gives slightly wider
  intervals: b3 `type` [3.81, 5.14], `dir /s` [3.17, 5.96], lines [4.22, 5.49].
  The verdict does not change (`b3-sensitivity.json`, `a9c-sensitivity.json`).
- **Spread between sessions.** Single 16-pair sessions range widely: b3 `type`
  0.4 to 9.0, `dir /s` −2.0 to 14.7, lines −0.3 to 11.7. b3 run segments for
  `dir /s` (s01–08 before the network outage, s09–28, s29–36 after the host
  reboot) gave 2.0 / 5.2 / 5.0. Short runs therefore cannot settle a 1–2 point
  question. Nothing was pruned.
- **Carry-over.** Every plain trial runs about 0.2 s after a hooked trial. The
  UI's CPU during plain trials is 9.7 / 2.2 / 7.2 ms. That is almost all its
  idle rate, so leftover drawing does not bias the baseline.
- **Host load.** The host was 37–58% busy during sessions (the guest workload
  itself, plus other work on the host). Per-session overhead correlates only
  weakly with it (Spearman |ρ| ≤ 0.27 for b3).

### UI CPU, latency, idle

Exact CPU per trial (`QueryProcessCycleTime`, medians), same harness:

| | a9 control | b3 | change |
|---|---:|---:|---:|
| `type` 1 MB, UI | 499.6 ms | 212.8 ms | −57% |
| `dir /s`, UI | 148.2 ms | 63.4 ms | −57% |
| small lines, UI | 194.6 ms | 132.6 ms | −32% |

Keypress to presented frame on b3, 63 trials per shell:
- cmd: median 4.35 ms [4.22, 4.64], p95 5.67 ms, max 8.92 ms.
- PowerShell 2: median 4.21 ms [4.07, 4.44], p95 6.35 ms, max 6.98 ms.

No trial took longer than 16.7 ms. A fresh a9 control on the same corrected
latency harness gave 10.09 / 10.11 ms (B8: 9.5 / 10.0).

Idle at a cmd prompt per 60 s:
- Win7: agent 24.2 ms, UI 222.4 ms.
- Win10: agent 30.5 ms, UI 303.4 ms.

B8 was 23/213 and 27/284, so idle use has not materially changed
(`b3-ui-audit.json`).

### Correctness and rendering

- **Gates.** Lint passes. 395 workspace tests pass. Package passes, with the
  DLL and app byte-identical in the standalone overlay, the zip and the Setup
  payload.
- **vm-smoke and vm-render.** vm-smoke passes 46/46 per guest, with the text
  goldens unchanged (`golden-integrity-b3.json`). vm-render passes on both
  guests.
- **Oracles.** All 14 oracles exit 0. History is 3000/3000 in order with no
  duplicates; dir is 1000/1000.
- **Tab titles and DLL cache.** Titles pass 9/9 and the cache passes 4/4 on
  both guests. A tampered DLL is refused and the shell keeps working through
  the scraper.
- **Byte identity.** All 59 WARP fixture renders are byte-identical to a9 on
  both guests: 52 corpus files plus 7 configured variants
  (`render-b3/*-comparison.json`). 200 changing frames (51,625,352 bytes per
  guest) are byte-identical to the frozen GPU references
  (`vertex-b3-probe.json`). These include resize, atlas changes, device loss
  and an extreme 1e20 quad.
- **Fallback when injection fails.** 15/15 fault cases pass on both guests
  (`apc-fault15-win*-final.log`): timeouts, denied rights, a missing DLL or
  export, a bad version, partial coverage and WOW64. In each case the child
  stays usable through the scraper. The same holds inside the real app
  (`harness/fault-root-v2-*`).

### Stale-pixel bug found and fixed

While the first fixed study (build b2) was running, a review found a bug in
the damage tracker. It swapped its "last painted" record on every Present,
even when nothing new had been uploaded. Consider this sequence: paint A,
paint B, present B again, then upload A. The tracker compared A against an
old A, while the screen still showed B. Regions that had changed were skipped,
and stale pixels stayed on screen.

The existing GPU test presented each frame three times. Because that is an odd
number, it hid the bug.

The fix:
- A regression test was written first and failed on the old code
  (`repeated-present-before.txt`).
- `Damage::commit` now swaps only when a repaint was prepared.
- The GPU check now alternates odd and even Present counts, and adds A/B/A
  scenes with zero to four repeated Presents.

The b2 study was stopped and excluded. Its rows were never pooled. A new
build, b3, went through every gate and check again. A fresh 576-pair study was
then run on b3.

### Still open

- **The B9 throughput target.** `type` misses by 0.06 points at the upper end
  of its interval and `dir /s` by 0.7 points. More pairs from the same build
  would only narrow the interval around the current estimates, about +4.6%,
  which is close to the limit. A real margin needs less work per frame or per
  injected child.
- **Variation in the measurement itself.** The same a9 binary measures 2–3
  points worse than in B8, and 16-pair sessions vary by 10 points or more.
  Before the next acceptance attempt, the measurement conditions should be
  pinned and recorded, for example whether the Win10 guest runs during Win7
  timings, or a standing a9 control interleaved with the candidate. Otherwise
  1–2 point effects stay hard to read.
- **APC saving.** The APC saves 0.26 ms per child, much less than the projected
  2.4 ms. Most of the remaining per-child cost is waiting for the loader and
  initialising the hook.
- **Win10.** The scraper and hook path on Win10 was checked for correctness
  only. No B9 throughput figures were taken there.

## B10 results (2026-11-18–19)

The frozen d25267d build passed the Win7 target for `type` and missed it
for `dir /s`. The latter's 95% upper bound was +5.24%, 0.24 percentage
points above the limit. The small-lines comparison with fe15554 remained
inconclusive. All 100 declared sessions finished before 04:35 on November 19.

### Throughput against plain hidden conhost

Before confirmation started, the orchestrator approved a shorter fixed study.
At seven minutes per session, 320 sessions would have taken about 37 hours.
The revised 100-session design budgeted 11 hours 40 minutes of timing and
included 1,280 pairs per workload for d25267d and 320 for fe15554.
Based on B9's dispersion, the projected upper half-width for `dir /s` was
0.78 percentage points, compared with 0.44 for the original design. The
baseline, estimator and stopping rule carry over. The exact interleaving
was recorded in `build/b10/confirmation-plan.json` before the first pair.

The fixed study used 80 candidate sessions and 20 interleaved fe15554 control sessions, each with 16 pairs per workload. The control occupied a rotating slot in each group of five. All 100 sessions passed their raw-row audits. Intervals use the original within-order paired medians, 10,000 bootstrap resamples and seed 811.

| Workload | B10, n=1280 (95% CI) | fe15554, n=320 (95% CI) | Verdict |
|---|---:|---:|---|
| `type` 1 MB | +4.35% [+4.01, +4.75] | +3.79% [+3.35, +4.49] | Pass |
| `dir /s` | +4.28% [+3.58, +5.24] | +5.95% [+4.06, +8.24] | Miss |
| Small lines | +5.19% [+4.69, +5.68] | +5.43% [+4.33, +6.33] | No resolved change |

Resampling whole candidate sessions gave 95% intervals of `type` 1 MB [+3.93, +4.84]%, `dir /s` [+3.58, +5.28]%, Small lines [+4.67, +5.77]%.
Resampling whole groups of five interleaved sessions gave candidate-minus-control differences in percentage points of `type` 1 MB +0.56 [-0.39, +1.28], `dir /s` -1.68 [-3.72, +0.24], Small lines -0.24 [-1.45, +1.41].

The executable paths and hashes, full schedule and stop rule are in `build/b10/confirmation-plan.json`. The primary tables are in `build/b10/c-s001-pooled.json` and `build/b10/f-s001-pooled.json`. Session intervals and direct contrasts are in `candidate-cluster.json`, `control-cluster.json` and `candidate-minus-control.json`.

In the candidate's directory trials, the paired median extra time in child
creation was 4.98 ms. The paired median excess from launch through exit was
10.76 ms. For fe15554 the corresponding figures were 4.99 ms and 15.23 ms.
For `type`, median UI CPU was 185.24 ms for d25267d and 206.90 ms for fe15554.
These are descriptive measurements from the fixed study. The paired phase
times are in `build/b10/stage-costs.json`. In separate Win7 frame probes,
both the candidate and control presented seven frames during the directory
workload. The four builds’ frame counts and UI main-thread cycles are in
`build/b10/frame-counters.json`.

### Win7 measurement conditions

In eight fresh fe15554 sessions, Win10's vCPUs used 11–14% of one host core
while Win10 was running and locked. Suspending Win10 reduced that to zero.
With Win10 suspended, pinning each Win7 vCPU to a separate physical core
eliminated migrations but raised median runnable wait from 6.77 to 26.63 ms
per second across the four vCPUs. The isolated comparisons therefore use
suspended Win10 with Win7 free to run on its original CPUs. The two lowest
`dir /s` overheads occurred with Win10 running and Win7 pinned.

The eight windows had the same 584 × 462 pixel rectangle at (60, 60). A 1 ms
sleep took 15.58–15.64 ms at session start. Both guests had cold-booted, and
the timing runs followed a separate warm-up. Despite the fixed placement,
scheduling and neighbouring VM state, the two eight-pair sessions in the
chosen condition gave `dir /s` overheads of +4.81% and +8.13%. The crossover
shows how pinning affected scheduling. It leaves substantial variation in
short timing sessions. Full crossover results and the selection rule are in
`build/b10/exploration.json` and `build/b10/B10-CURRENT.md`.

To estimate how much spread 16 pairs alone could produce, we shuffled B9's
pairs between sessions while preserving workload, block position and trial
order. For `dir /s`, the median standard deviation across shuffled sessions
was 3.30 percentage points. The real sessions had a standard deviation of
4.14 points. Short samples explain much of the spread, and pairs from the
same session also move together. The original measurements cannot tell us
what caused the extra variation. See `build/b10/b9-session-noise.json`.

Across the 80 candidate sessions, the standard deviation of the session-level `dir /s` overhead was 3.03 percentage points. Win10 vCPUs accumulated zero runtime in every session. The median 1 ms sleep at session start ranged from 15.56 to 15.65 ms. Spearman correlations between session overhead and other host CPU use, Win7 vCPU runnable wait, and starting UI working set were -0.02, +0.19 and -0.02, respectively. These are observational comparisons within the fixed timing condition.

### Candidate screening on Win7

Each A/B used four independent sessions of 12 pairs. The table gives the change in elapsed time relative to fe15554 and the within-order 95% interval. Negative values mean faster completion.

| Change | `type` 1 MB | `dir /s` | Small lines | Decision |
|---|---:|---:|---:|---|
| Skip blanks overwritten in the same output chunk | +0.24% [-0.96, +1.98] | +2.71% [-2.87, +6.11] | -0.68% [-2.16, +1.22] | Retain |
| Share WARP quad vertices | +0.38% [-0.50, +1.25] | -1.26% [-6.63, +2.99] | +0.96% [-1.02, +2.36] | Drop |
| Read just the title and directory for tab labels | -1.70% [-3.89, +0.82] | -2.76% [-8.16, +2.59] | +2.21% [-1.89, +4.09] | Drop |

The retained blank-cell change reduced `type` UI cycles by 9.05% (95% CI 6.10–11.86% lower). Median UI CPU fell from 209.38 to 189.36 ms per trial. All nine elapsed-time intervals include zero. The indexed and title changes also fell short of the UI CPU retention threshold.

### Correctness and responsiveness

Lint and 395 workspace tests passed. The 4,569,132-byte packaged standalone matched the screened blanks.exe byte for byte. The standalone, ZIP and installer contained identical hook DLL bytes. The application SHA-256 is `7ccf25fbb44ebfc0aeaa3e55439f6ab004c9659f9ccffbc938076bb4bd07e457`. All 46 text goldens matched fe15554 byte for byte.

| Check | Win7 | Win10 |
|---|---|---|
| Stock vm-smoke | 46/46 | 46/46 |
| Stock vm-render | Pass | Pass |
| Native oracle exits | 7/7 | 7/7 |
| Ordered history, then directory entries | 3000/3000, 1000/1000 | 3000/3000, 1000/1000 |
| Tab titles | 9/9 | 9/9 |
| Cache stages and tampered DLL refusal | 4/4, Pass | 4/4, Pass |
| WARP images identical to a9 and fe15554 | 59/59 and 59/59 | 59/59 and 59/59 |
| Idle agent / UI CPU, ms per 60 s | 22.45 / 229.62 (control 22.60 / 220.12) | 26.97 / 283.61 (control 25.81 / 276.82) |

The single idle samples put Win7 UI use 9.50 ms per minute above the control and Win10 UI use 6.79 ms per minute above it. A separate check repeated the same 60-second idle measurement in six pairs
per guest, alternating which build ran first. The paired median UI differences
were −2.48 ms/min on Win7 (range −8.26 to +5.12) and +1.11 ms/min on Win10
(range −6.93 to +4.12). The corresponding agent differences were −0.52 and
+0.15 ms/min. The initial UI increase did not recur consistently. All 24
measurements and the prospective schedule are in `build/b10/idle-pairs.json`
and `build/b10/idle-pairs-plan.json`.

Win7 keypress to a presented frame, in milliseconds.

| Shell | Trials | B10 median (95% CI) | B10 p95 / maximum | Over 16.7 ms | fe15554 median / maximum |
|---|---:|---:|---:|---:|---:|
| cmd | 63 | 4.22 [4.06, 4.35] | 5.46 / 6.26 | 0 | 4.222 / 7.061 |
| powershell | 63 | 4.18 [3.94, 4.41] | 5.78 / 6.59 | 0 | 4.019 / 6.939 |

On Win10 the original B9 animation checker rejected the fourth of four snapshots.
The raw terminal dump records synchronized output enabled at that instant. The
top of the artwork matches frame 156 and the rest matches frame 155, cell for
cell. The unchanged fe15554 control reproduced the same effect between frames
140 and 141. The smoke probe dumps the live terminal during playback. The UI
holds presentation until synchronized output ends.

The six fixed repeats gave three passes in three candidate runs and two passes
in three control runs with the unchanged checker. Across the original and repeat
runs, all 26 snapshots taken outside a synchronized update matched complete
artwork. The other two matched adjacent frames during updates. All seven runs
had clear margins and restored the primary screen. The original failure and all
six repeats are preserved in `build/b10/boo-reconciled.json` and their raw
snapshots under `build/b10/harness/`.

The per-check status logs, image comparisons and raw measurements are in `build/b10/gate-summary.json`, `build/b10/render-overnight/` and `build/b10/harness/`.

All 9,600 timing rows passed the session audits. After timing, all four Win7 vCPUs had their original 0–11 affinity, and Win10 was running with Sal signed in on the console. The independent checks of the schedule, counts, build hashes and estimates are in `build/b10/final-audit.json`.

## B11 results

Across all 80 B10 sessions on d25267d, the extra child-creation cost for
`dir /s` relative to small lines was larger with the hook. In a comparison
paired within each block, the median additional gap was **2.87 ms** across
sessions (range 2.40–3.61 ms). The corresponding gap for `type` relative to
small lines was 2.78 ms. In plain hidden conhost, the median directory-minus-lines
difference was 0.007 ms.

All three workloads use the same call to `CreateProcessW`. Both `dir` and
`type` launch `cmd.exe`, while small lines launches `line-writer.exe` directly.
The timer ends when the API returns. The workload order was fixed, so these
measurements cannot separate the effect of the executable from its position
in the block or identify the dominant internal stage. These figures describe
the d25267d executable in the original B10 study.
The calculation and per-session evidence are in `build/b11/`.

### Randomized workload order on Win7

Eight fresh sessions ran all six permutations of type, directory and small
lines twice each, once in each plain/hooked trial order. All 576 timing rows
matched the declared sequence. The same d25267d executable, plain hidden
conhost, workloads, window and AC/quiet checks were used throughout.

| Hooked-minus-plain creation time, ms | First | Middle | Last |
|---|---:|---:|---:|
| `type` (`cmd.exe`) | 5.49 | 5.63 | 5.40 |
| `dir /s` (`cmd.exe`) | 5.05 | 5.40 | 5.35 |
| Small lines (`line-writer.exe`) | 2.16 | 2.17 | 2.32 |

Averaged equally over positions and trial orders, the two cmd workloads added
**3.17 ms** more creation time than small lines (session-bootstrap 95% CI
3.03–3.34). Directory alone added 3.05 ms [2.93, 3.17], and type added
3.29 ms [3.10, 3.52]. Across workloads, middle minus first was +0.17 ms
[−0.08, +0.42] and last minus first was +0.12 ms [−0.15, +0.38].
The position intervals exclude an explanation on the scale of the original
2.8 ms gap. The child image and its command line still vary together. See
`build/b11/order-plan.json` and `build/b11/order-results.json`.

### Where directory time went after creation

On d25267d the B10 estimate for directory overhead after creation was 5.50 ms,
down from 9.49 ms on fe15554. The runner waits on the workload's process handle
and reads the clock as soon as the wait returns. Terminal work that happens
after that reading falls outside the reported wall time.

A separate diagnostic build recorded six directory runs and six runs of each
other workload. For directory, the agent spent a median **2.37 ms** active in
loops entirely between creation and the end of the wait. That included 0.65 ms
replaying classic console output, 0.63 ms reconciling the screen, and 0.15 ms
on metadata. On the UI thread, work to build or present frames overlapped the
same interval by **3.71 ms**. The median spacing between agent ticks was
9.70 ms and between displayed frame starts it was 78.23 ms (each run weighted
equally). Three frames were presented within the interval. Two more
were presented between the end of the wait and the harness observing the result.

Across the wider interval from command submission to result collection, the
UI fed 69,434 bytes (median) through the output ring. Draining it took 0.47 ms
and feeding the VT parser took 2.88 ms. Row-key preparation took 0.41 ms and
cache lookup 0.54 ms. The reader never slept for a full ring in any of the six
directory runs. The measurements overlap across threads and some stages nest,
so adding them would overstate their contribution to the 5.50 ms excess.
Exact timing boundaries and all 18 trials are in `build/b11/profile-results.json`.

### Isolated changes against d25267d

One change wrote a short directory line and its remaining blank cells in reading
order when the next byte already reset the cursor. This removed a cursor jump
from the replay stream. The other change shortened the renderer's row cache
key by encoding a cell style only where it changed. The cache still compared
the full row, including text, widths and style boundaries.

Each change ran alone for four sessions of twelve pairs per workload. Each
pair ran both terminals on the same desktop. The first window alternated in
ABBA order across sessions and trial order reversed on alternate blocks.
Negative numbers favor the change. Intervals are the B10 within-order 95%
bootstrap intervals (10,000 resamples, seed 811).

| Change | Workload | Total wall change, % | After-creation change, ms | UI CPU change, % |
|---|---|---:|---:|---:|
| Replay in reading order | Type 1 MB | −1.09 [−2.52, +0.78] | −20.13 [−49.85, +15.58] | −0.83 [−7.96, +7.86] |
| Replay in reading order | Directory | +0.82 [−1.80, +2.46] | +1.73 [−4.30, +6.60] | +7.98 [−12.52, +22.75] |
| Replay in reading order | Small lines | −0.08 [−2.01, +1.95] | −1.23 [−27.08, +26.49] | −6.60 [−11.01, −1.30] |
| Compact row cache key | Type 1 MB | +0.12 [−0.96, +1.50] | +2.65 [−18.71, +29.17] | −1.47 [−9.35, +10.22] |
| Compact row cache key | Directory | +0.28 [−1.63, +3.51] | +0.36 [−3.72, +8.88] | +0.14 [−11.82, +15.11] |
| Compact row cache key | Small lines | −0.38 [−1.99, +1.44] | −5.41 [−26.63, +19.86] | +3.08 [−3.02, +7.69] |

Small-lines UI CPU fell 6.60% with the replay change. Neither primary workload met the declared wall or UI CPU rule, so
both changes were dropped. Both focused tests failed on d25267d and passed
on their respective candidate builds (19 replay tests and eight screen
tests). The full gate set and fresh confirmation were conditional on
retaining a candidate. The latest confirmed directory result against plain
hidden conhost remains B10's +4.28% [+3.58, +5.24], which misses the target.

The order study and isolated comparisons each produced 576 audited timing
rows. After timing, Win10 resumed with an active console session, and all
four Win7 vCPUs had their original 0–11 affinity. The patches, binary hashes,
session audits and selection are in `build/b11/`.

## Default VT output on Windows 7

`v7-win7-vt = true` is the default. Hooked `WriteConsoleA`,
`WriteConsoleW` and synchronous console `WriteFile` interpret escape
sequences even when the application did not request VT output. The hook uses
the native text ring and bounded row credit for classic text. An escape or a
multibyte UTF-8 byte write transfers ownership to the VT stream. The agent
drains prior native output and applies the current pen and output mode before
admitting that stream. Win7 conhost mishandles multibyte UTF-8 output, so the
hook forwards UTF-8 bytes directly, including plain text and code points split
across writes. It keeps the VT parser state across
write boundaries. Native cursor, attribute, fill, scroll and query calls use
the same ordering as explicitly enabled VT. Printable text goes through the
terminal parser as usual, including text that resembles a sequence without an
escape introducer. Console byte writes use the console output code page.

`GetConsoleMode` reports the mode the application requested. An application
that tests the VT bit on startup can continue to take its classic path. An
application that explicitly enables it still sees that bit and can use its VT
path. This preserves the output-mode probes of classic editors and avoids
advertising VT input to PSReadLine-style applications. The hook tracks implicit
output interpretation separately and leaves input modes unchanged. [Microsoft console output modes](https://learn.microsoft.com/en-us/windows/console/setconsolemode)
describe the separate input and output flags.

Use `v7-win7-vt = false` or `--v7-win7-vt=false` for scraper-only output.
The hook never takes VT ownership: implicit activation is off, and
`SetConsoleMode` with `ENABLE_VIRTUAL_TERMINAL_PROCESSING` goes to conhost
unvirtualized, where Win7 rejects it as it does without Voyager7. Every write
lands natively and the scraper reads it from console cells, so VT applications
show their escape characters. The hook still handles input, resize barriers,
titles, the working directory and native row credit. This separates VT-path
bugs from scraper bugs and is a user escape hatch. Before 2026-11-20, false
only disabled implicit activation and applications that enabled VT still got
the VT stream. An empty value restores the default. Config reload applies the
policy to new tabs. ConPTY and the Windows 10 scraper path are unaffected.

DECCOLM in the hook's VT stream follows the ConPTY behavior. The agent's own
terminal model reports the mode-40 switch or a RIS from 132 columns after the
record that contains it. The agent stops draining at that record and resizes
the hidden console under the call lock, with the same native resize, model
resize and snapshot reset as a host resize. A producer that holds the call
lock defers the resize to a later tick while draining continues. The host only
fits its window, as for bundled ConPTY, and never sends its own resize for it.
A producer's own native call made before the agent reaches the switch still
sees the old width, because VT records are asynchronous. Cygwin 3.4.10 on Win7
emulates escape sequences through console calls and writes no VT, so vttest's
132-column screens stay at 80 columns, as in plain conhost.

The hook covers x64 console programs it attaches to. The scraper alone cannot
recover escape sequences from console cells. A known unhooked child such as
WOW64 starts after the implicit stream hands its viewport back to conhost,
where the scraper carries the child's literal output. If the initial hook is
unavailable or the DLL fails verification, the session starts in scraper-only
mode. An unhooked writer running concurrently with a VT owner retains the
existing mixed-ownership limits.

The guest tests cover cmd `type`, PowerShell 2.0 `Write-Host`, a child that
starts a colour sequence with `WriteFile` and finishes it with `WriteConsoleW`,
native cursor, pen and fill calls on either side, the off setting, classic
output, plain UTF-8, and the WOW64 handoff. The portable ledger test checks that ASCII
continues to stream while an escape triggers the ordered transfer only with
implicit VT enabled. The 46 golden fixtures are VT replays independent of
hook output mode. They run with the stock `vm-smoke` configuration.

The Win7 visual rerun has both plain cmd and plain PowerShell 2.0 lanes.
Both render the three color demos and preserve all 512 colored throughput
rows. PowerShell preserves all eight reflow paragraphs at 80, 40 and 100
columns. Cmd preserves the eight START/END pairs at each width and still has
Unicode payload damage in `unicode` and `wrap-reflow`. The separate b9f7ab9
cmd control with the mode helper retained zero matched reflow pairs.
[Visual report](../../build/visual/REPORT.md) ·
[Contact sheet](../../build/visual/overview-win7-vt-default.png).

Lint, packaging, 397 workspace tests and eight Win7 guest assertions passed.
The packaged x64 hook imports only kernel32. Stock `vm-smoke` passed all 46
replay fixtures on each guest, with all 46 goldens byte-identical.
`vm-render` passed on both guests. Both B10 oracle runs passed all seven
probes, with 3,000 ordered history marks and 1,000 expected directory entries
on each guest. Both validated nine title stages and all four cache cases,
including fallback after a tampered DLL was refused.
[Guest gate status](../../build/win7-vt-default/vm-gates.tsv) ·
[Golden hashes](../../build/win7-vt-default/goldens.log).

### Win7 performance against b9f7ab9

The frozen 49f89c6 candidate and interleaved b9f7ab9 control completed the
declared B10 plan. Each build had 128 pairs per native workload and 32 for
the 1 MB ANSI file. Each pair starts the same workload in hidden conhost and
Voyager7, with alternating run order. Overhead is the mean of the two
within-order medians. The 95% intervals use 10,000 bootstrap resamples with
seed 811. The direct contrast resamples the interleaved session groups.

| Workload | 49f89c6 overhead vs hidden conhost (95% CI) | b9f7ab9 overhead vs hidden conhost (95% CI) | Candidate − control, pp (95% CI) |
| --- | ---: | ---: | ---: |
| `type` 1 MB | +5.06% [+4.00, +6.19] | +5.78% [+4.36, +6.99] | −0.72 [−2.87, +1.38] |
| `dir /s` | +7.10% [+4.88, +9.16] | +6.03% [+2.75, +8.19] | +1.07 [−1.45, +4.83] |
| Small lines | +6.33% [+4.60, +7.84] | +3.08% [+1.72, +4.60] | +3.26 [−0.03, +5.84] |
| `type` 1 MB ANSI | −36.75% [−38.50, −35.80] | +8.32% [+5.85, +9.85] | −45.07 [−46.16, −43.71] |

The native measurements establish no regression against b9f7ab9 at the 95%
level. The small-lines point estimate is slower, and its interval still
allows up to 5.84 points of overhead. The ANSI case measures end-to-end
wall time with two different rendering behaviors. The candidate interprets
colours and the control prints literal codes. Their raw hooked medians were
1,180 ms and 2,021 ms respectively. The direct ANSI interval comes from two
session groups.

| Shell, 63 trials per build | Candidate median (95% CI) / max, ms | b9f7ab9 median (95% CI) / max, ms |
| --- | ---: | ---: |
| cmd | 4.700 [4.590, 4.892] / 12.467 | 4.305 [4.154, 4.548] / 7.870 |
| PowerShell 2.0 | 4.619 [4.416, 4.982] / 7.546 | 4.239 [4.031, 4.447] / 6.627 |

Both builds passed the 16.7 ms limit in all 63 trials per shell. The candidate
medians are about 0.4 ms higher. The two latency runs had different host load
and screen capture times, so the comparison alone cannot attribute the
difference to the change.

The 60-second idle check measured 25.25 ms agent and 270.44 ms UI CPU on
Win7, versus 24.93 ms and 243.18 ms on b9f7ab9. Win10 measured 29.64 ms agent
and 393.84 ms UI CPU, versus 29.88 ms and 619.01 ms on b9f7ab9. These are
single samples on each guest and build.

The first wait in the resumed run lasted about 17 minutes before the
install coordination pause. The runner waited 1 hour 2 minutes for
`build/win10-tools/DONE` and roughly five more minutes for a fresh quiet
window. Another host-load wait delayed the control latency run. Every
admitted throughput session passed the AC, raw-row and suspended-Win10
audits. The interrupted first control slot was archived as invalid
(`aborted for owner use, cancelled`) and rerun in its original place. Only
the 20 valid sessions and their 1,664 rows enter the estimates. Win10 was
resumed after timing and both guests were left running.

[Timing plan](../../build/win7-vt-default/timing-plan.json) ·
[Performance results](../../build/win7-vt-default/b10.log) ·
[Direct confidence intervals](../../build/win7-vt-default/contrasts.json) ·
[Quiet checks](../../build/win7-vt-default/timing-quiet.log) ·
[Install wait](../../build/win7-vt-default/tools-wait.log) ·
[Run interruptions](../../build/win7-vt-default/performance-resume.log) ·
[Idle samples](../../build/win7-vt-default/idle.log).
