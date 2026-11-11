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
