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
(responsiveness on the real desktops). `cargo xtask vm-*` takes the shared VM lock itself; never wrap it in an outer
flock. Only direct `python3 scripts/win7vm.py` calls need the explicit lock.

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

1. Memory: census and budgets are in [memory.md](../guides/memory.md). Idle now measures
   26.91 MiB (Win7) / 37.47 MiB (Win10); row cache is 871,296 bytes at 80x24.
   Internal Ghostty/cache and foreign graphics/heap residual splits remain open.
2. Surface row cap removed. Last-row tests pass at 240x67 and 240x128; real
   desktop checks pass at 212x74 on both guests, with grid-proportional storage.
3. Latency: app submission is now below 17 ms on both VMs. Win10 DWM/WARP
   compositor completion is about 21 ms; physical visibility remains unverified.
   See [the latency investigation](../research/latency-2026-11-06.md).
4. Mouse input, logical selection, clipboard shortcuts and wheel routing are wired;
   see the mouse outcome below for desktop coverage and ConPTY translation limits.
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
results are in [the investigation](../research/latency-2026-11-06.md).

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
foreign-memory costs are documented in [memory.md](../guides/memory.md).

Workspace lint and tests pass, including all approved text goldens; none changed.
The release exe is 3,261,440 bytes. Remaining limits: foreign D3D/WARP/heap costs
are measured as residuals, not individually attributed; Ghostty pages/scrollback
and individual cosmic-text internal caches are not independently tagged.

`cargo xtask vm-render` passes on both guests: WARP baseline images, bidi style,
ADR 0007 UDHR/mixed/prompt/wrap joining, and CJK/emoji foreground coverage. All
VM work held the shared lock; no guest-agent outage or reboot occurred.


## Mouse and clipboard outcome

The Surface now receives captured Win32 pointer events, maps padded physical
pixels through the rendered row's visual-to-logical cell map, and uses Ghostty's
public mouse encoder. X10, normal, button-event and any-event tracking, legacy,
UTF-8, SGR and urxvt cell encodings and focus events need no Ghostty patches.
Shift bypasses application reporting. Selection highlights logical ranges at each
cell's visual position, including non-contiguous highlights on mixed bidi rows.

Click-drag selects cells, double-click selects Unicode alphanumeric/underscore
words, and triple-click selects the visible soft-wrap chain. Copy follows logical
order, joins soft wraps, preserves hard CRLF breaks and trims trailing blanks.
[ADR 0008](../adr/0008-alpha-selection.md) records the conservative clearing rule,
clipboard caps, keybindings and drag boundary policy. The owner approved the
selection highlight `bidi-selection.png` (now in `crates/v7-text/tests/golden/`,
checked by `approved_selection_golden`). Other approved images are unchanged.

Ctrl+Shift+C, Ctrl+C with selection and right click copy through Windows 7
CF_UNICODETEXT. Ctrl+Shift+V and right click without selection reuse the existing
bounded sanitized/bracketed paste encoder. Primary-screen wheel input scrolls the
Ghostty viewport three rows per notch; output and forwarded keyboard input return
to bottom. Reporting sends wheel events to the app; alternate-screen mode 1007
uses Ghostty's key encoder for arrow keys. Hover without reporting or dragging
continues to produce zero frames, builds and uploads.

Desktop acceptance uses an interactive Sal scheduled task on both guests. It
adds a known ASCII/Arabic replay, drag-copy checks and wheel history round trips.
On Win10 a native fixture receives paste through ConPTY; a
bounded opt-in `--diag-input` trace records exact submitted VT bytes. Diagnostic
`--diag-vt PATH` replays mode requests on Surface damage (only with `--diag-file`)
because this guest's ConPTY consumes the fixture's output mode requests. The
fixture's initial ReadFile sees paste text after ConPTY removes bracket framing;
VT encoding is checked separately at the pipe boundary. This distinguishes the
Surface's output from ConPTY's console-input translation.

The Win10 guest did **not** deliver either SGR or legacy mouse reports as native
console mouse records in this fixture. The desktop check prints this as a LIMIT,
and verifies exact encoded bytes at the ConPTY input boundary instead. Thus VT
mouse reporting is tested through submission, not proved end-to-end in a native
console app on this guest. All requested mouse formats and focus encoding exist
in the pinned C API; no Ghostty source was modified. Windows-specific Win32 input
mode 9001 is not exposed by this pinned VT implementation and is not implemented
here. Future Backend work may need to handle that transport for native apps.

Final validation: `cargo xtask lint` and `cargo test --workspace` pass, including
all approved text images and the new hit-test/encoder/viewport/selection tests.
`cargo xtask vm-render` passes on both guests. `cargo xtask size` reports
**3,274,752 bytes**; executable and both desktop helpers pass the Win7 import
check. All VM commands held the shared lock; no guest-agent outage or reboot.

Latest `vm-desktop`: **win7 25 PASS / 0 FAIL**, submission 8.632 ms; **win10
28 PASS / 1 FAIL**, submission 9.556 ms, compositor completion 36.879 ms against
the unchanged 35 ms limit. All eight additional Win10 checks pass, as do all four
additional Win7 checks. The unresolved Win10 assertion is the existing compositor
latency assertion; it also measured 37.490 ms and 36.879 ms on successive isolated
runs. Earlier runs passed all original 21 assertions on each guest. Some Win7
runs also exceeded the 17 ms submission bound (18.530 and 19.531 ms); the final
Win7 run passes it. These results do not establish a clean final desktop gate on
Win10. No threshold was raised and no timing assertion removed.

## Configuration superset migration

ADR 0009 records the owner-approved target and supersedes ADR 0008. The generator
extracts 219 pinned Ghostty keys and compatibility names. Fifteen inventory keys
are implemented, 204 are accepted with one unsupported diagnostic per key. The
two Voyager7 bidi extensions are additional. Implemented Ghostty keys:
`config-file`, `selection-clear-on-typing`, `selection-clear-on-copy`,
`selection-word-chars`, `mouse-reporting`, `mouse-shift-capture`,
`mouse-scroll-multiplier`, `copy-on-select`, `clipboard-trim-trailing-spaces`,
`clipboard-paste-protection`, `clipboard-paste-bracketed-safe`,
`right-click-action`, `clipboard-read`, `clipboard-write`,
`clipboard-write-limit-bytes`. `context-menu` reports its copy-or-paste fallback.

Windows defaults load `%APPDATA%\Voyager7\config` then `config.ghostty`;
`--config PATH` selects an explicit file. Includes are deferred and bounded.
Unknown and unsupported keys are nonfatal. Diagnostics appear on stderr/debug
output and in `+show-config PATH` input/diagnostic reports. Host tests cover
includes, optional files, cycles, repeated entries, resets, hashes and CLI forms.

Selection uses terminal-owned tracked pins plus independent validity refs to
reject copy when pruning discards either endpoint. Host tests cover output,
viewport motion, reflow, pruning and reset. Erasing cells preserves row anchors
and copies current (empty) contents. Copy and paste allocate explicitly using
queried source/output sizes and checked reserves, replacing the 1 MiB/16 KiB
caps. Copy shortcuts are Ctrl+Shift+C/Ctrl+Insert; Ctrl+C reaches the application.
Right-click retains selection by default. Paste protection uses MessageBoxW,
with bracket-end injection still unsafe even in bracketed mode.

The C API exposes OSC 52/OSC 5522 clipboard effects. Voyager7 now mediates these
synchronously with allow/ask/deny policies and Win7 dialogs. Text/plain system
clipboard content is supported; primary/selection and non-text representations
are declined. The OSC 5522 decoded transaction limit is set through the C API;
OSC 52 retains upstream's escape-sequence limit. Response storage is pre-sized for explicit clipboard reads; ordinary query
replies never grow it themselves (storage starts at 8 KiB). A flood regression
test verifies the default bound.
Host tests cover OSC 52 write/read and a read larger than 16 KiB.

XTSHIFTESCAPE state is internal upstream but is not exposed by the pinned terminal
C getters; the four config values work without application overrides. The pinned
word boundary default includes a colon, so a default double-click selects the
path after `C:`. Removing colon through `selection-word-chars` selects the whole
drive path; host tests prove both. This conflicts with the requested whole-path
example under the exact default and remains an owner decision.

The desktop helper now checks output-preserved selection, Ctrl+Insert, Ctrl+C
forwarding, typing-clear/right-click paste, unsafe-paste confirmation and
bracketed-paste bypass. Final verification: `cargo xtask lint` and `cargo test --workspace` pass, including
all approved golden tests; approved files remain untouched. `cargo xtask vm-render`
passes on both guests. `cargo xtask size` reports **3,330,560 bytes** against the
5,000,000-byte budget; the application and desktop helpers pass Win7 imports.

The final unmodified `cargo xtask vm-desktop` run passes **win7 32 PASS / 0 FAIL**
and **win10 52 PASS / 0 FAIL**. Submission was 12.224 ms on Win7 and 12.190 ms on
Win10; Win10 compositor completion was 25.174 ms. Logs are in
`build/vm-desktop/win7.log` and `win10.log`. The probe initializes its Win32 message
queue and verifies foreground activation before injecting keyboard chords; it
never sends them to another foreground window. IME clearing is tested through
copy attempts rather than pastes, so it cannot consume the native fixture's
first ReadFile. Ctrl+C is tested with a freshly restored selection after paste.
Unsafe paste cancellation and bracketed multiline pipe bytes are both checked.
Paste delivery and dialog automation require ConPTY and run on Win10; Win7
covers local copy, anchored selection, scrolling and IME clearing.

Earlier isolated runs exceeded the unchanged timing limits, including 58.099 ms
and 85.273 ms compositor completion. A temporary reduced probe in
`build/vm-latency-debug/` reproduced this without mouse tests. Alternating the
starting revision (`ededa1e`, exactly 3,274,752 bytes) and the new build showed
similar submission times but different compositor waits; the config-only commit
also produced both a pass and a failure. Shifting only the reduced probe's trigger
by 8 ms yielded 25–28 ms compositor completion. These samples do not establish a
rendering regression or guarantee repeatability; the diagnostic DWM bound remains
phase-sensitive. No rendering policy, gate, or threshold was changed to obtain
the final pass. There were no guest-agent outages or reboots.

Remaining decisions/limits: the exact Ghostty colon boundary conflicts with
whole drive paths and URL schemes; XTSHIFTESCAPE lacks a C getter; explicit
clipboard transactions are an allocation-policy exception documented in ADR
0009. Large pastes still use the existing synchronous ConPTY write path. The
native ConPTY fixture still does not deliver mouse reports as console records;
encoded mouse bytes are verified at the pipe boundary, as before.

## W24: Ghostty CLI action compatibility (2026-11-07)

[ADR 0010](../adr/0010-cli-superset-of-ghostty.md) extends the one-way superset
rule to CLI actions. The generated vendor inventory has 19 actions. Twelve are
implemented: version, help, show-config, validate-config, explain-config,
edit-config, list-fonts, show-face, list-colors, list-keybinds, list-actions,
and the owner-requested temporary boo. The other seven (including ssh) exit
nonzero with `not supported yet in Voyager7`. Every action has `-h`/`--help`.

Documentation, X11 color names and animation art are generated from the pin;
all Rust logic is our own. MIT notices are beside the data and in licenses/.
Compressed config docs are 49,243 bytes, keybind docs 7,500 bytes, and all 235
frames 69,251 bytes. No approved golden is changed.

`cargo xtask vm-cli` passes on win7 and win10 through real cmd.exe invocations
via win7vm.py, with internal VM locking. It exercises all action help, the
implemented commands, validation failures, unsupported commands/options,
legacy font reports, decimal/hex codepoints, redirected animation, colors,
cmd pipes and PowerShell redirected output. Both logs finish with
`ALL CLI CHECKS PASSED` (`build/vm-cli/win7.log`, `win10.log`). Sample outputs:
`U+41 « A » found in face “Consolas Regular”.`, `red = #ff0000`, and
`Voyager7: +ssh: not supported yet in Voyager7` (exit 1).

The application retains its GUI subsystem, attaches to the parent console,
preserves file/pipe handles, and never allocates a console or waits for stdin.
Interactive cmd can print its next prompt before a GUI program finishes;
use `start /wait` for strict prompt ordering (ADR 0010). That Windows limitation
remains; script and pipeline output was verified. Interactive animation and
manual closing of the default Notepad editor are not automated by this suite;
the editor path is tested with an EDITOR stub and file creation.

Baseline size was **3,330,560 bytes**. The isolated CLI implementation measured
**3,550,720 bytes** (+220,160). The final verified staged build including the
concurrent committed selection/ConPTY/emoji changes is **3,556,352 bytes**
(+225,792 overall), below 5,000,000. It passes Win7 imports. See
[the action-by-action acceptance report](../history/cli-acceptance-2026-11-07.md). Every CLI commit's exact staged source tree is
exported and passes `cargo xtask lint` and `cargo test --workspace`; this avoids
including the other agents' unfinished files in either the commits or the gates.

## Resize, scrolling and TUI investigation (2026-11-07, incomplete)

`95843bc` fixes double/triple-click drag granularity. The regression reproduces
exactly `Corpo` instead of `Corporation.` under the old motion behavior. Word
extension in both directions, reversal and soft-wrap line extension pass host
checks; shared word-selection gestures pass on both Windows guests.

`228f32c` disables Ghostty's history pull when starting ConPTY. A growth
regression proves the old default reveals an extra history row and shifts the
active origin away from a Backend that cannot retrieve history. This is a
partial correction, not closure of the owner's scrolling/resize bug.

`cargo xtask vm-tui` adds shared deterministic replay and selection invariants,
ConPTY flag probes, controlled protocol capture, PSReadLine `ls`/Ctrl+L twice
with and without resizes, cmd `cls`, and a strict live numbered-output storm.
The replay changes widths and heights, scrolls during output, checks every one
of 240 numbered rows exactly once in order, and resizes an alternate-screen
replay. Win7 passes the shared replay/selection checks and skips ConPTY. Win10
passes those checks but **fails the live output invariant**: separate runs kept
206/240 and 213/240 rows. All 240 numbers exist in the second raw pipe trace;
27 are missing from the final VT grid. No renderer runs in that probe. The
remaining loss is at the resize/repaint/VT-state integration boundary.

The controlled PowerShell reproduction did not produce the owner's negative
cursor exception; it reports settled size 80x24 and no exception. Bug 2 remains
unresolved. Native alternate-screen TUI resize and automated GPU/grid equality
also remain unproved. Opt-in desktop diagnostics now save `.vt.txt`,
`.screen.txt` and `.bmp` together to permit direct comparison on a failing run.
The ordinary `--conpty-smoke` remains independent; the strict checks require
`--conpty-smoke --tui-stress` and are invoked by `vm-tui`.

Inbox Win10 accepts flags 0, 2, 4 and 6 but their controlled resize traces were
byte-identical (331 bytes each), including repaint, with no mode 9001 request.
No undocumented flag is enabled in production. See
[tui-parity-2026-11-07.md](../research/tui-parity-2026-11-07.md) for the feature ledger,
protocol capture and limitations. Actual Claude/Codex version-specific use is
not certified; neither tool nor Node was found on the guest-agent PATH.

Workspace lint and tests passed before each investigation commit, with approved
goldens untouched. The combined executable measured 3,580,928 bytes, below
5,000,000; Win7 import checking passed. VM artifacts are in `build/tui-*.txt`
and logs in `build/tui-*-vm.log`. The strict Win10 gate is intentionally red;
this task is not complete.

## Noto emoji sidecars and system preference (2026-11-07)

`cargo xtask sidecar` now fetches SHA-256-pinned Noto Color Emoji 2.051 (CBDT)
and Noto Emoji 3.002 (Google Fonts variable TrueType, shipped under the
NotoEmoji-Regular.ttf filename), plus both OFL notices. The color bytes match
Ghostty; its static monochrome 3.005 differs from our pinned 3.002 variable.
The 1.98 MB file is the unmodified upstream variable build, not an accidentally
expanded copy of Ghostty's 0.88 MB static face. Exact URLs, hashes, licensing,
format checks and package sizes are in [emoji-sidecars.md](../guides/emoji-sidecars.md).

The final owner policy follows explicit/configured families, then Windows'
Segoe UI Emoji preference, remaining platform/installed faces, then Noto. Win7
has no system color face, so Noto Color precedes monochrome platform symbols.
Text retains the existing platform order with monochrome Noto last. With Noto
Color present, HarfRust requires one non-missing glyph per complete emoji cluster.
Split flags, England tag sequences and split ZWJ pieces fall through to Noto
without font-name exceptions. Without sidecars, cmap-only behavior is unchanged. Noto's
incomplete OS/2 range bits cannot exclude its supplementary glyphs. Missing
sidecars retain the historical policy. `candidates` keeps its original signature;
provenance rather than path spelling controls sidecar priority. Live arriving
emoji reconfigure the font set and frame caches while retaining selection.

Ordering tests, the real-font ligature/RGBA/alpha test, workspace lint/tests and
all approved golden comparisons pass; no approved golden was changed.
`vm-render` adds unapproved `build/vm-fonts/{win7,win10}/noto-candidate.bmp` files
with ZWJ families, flags, skin tones, keycaps, selectors and Arabic context.
These exercise Noto Color on Win7 and Segoe UI Emoji on Win10, subject to
explicit primary glyphs and coverage fallback.

The isolated interactive 80×24 WARP census passes idle budgets: **27.06 MiB
Win7 / 37.64 MiB Win10**, against 30/40 MiB. Emoji-filled screens measure
**29.42 / 38.61 MiB**. Noto fresh-cache rasterization at nominal 16 px measures
**913 / 1,004 µs**, with **2 / 0 µs** cache hits. These are CPU raster costs, not
first-frame/visibility latency. [memory.md](../guides/memory.md) records exact bytes,
measurement limits, artifact paths and reproduction. Sidecars add 12.08 MiB
unpacked (11,139,006 ZIP bytes); release exe **3,615,232 bytes**, under 5 MB;
Win7 imports pass. No fonts were embedded, branch created or changes pushed.

Lebanon and England both select Noto Color on Win10 after Segoe fails the
one-glyph check. The measured total candidate-shaping cost is 0.332/0.239 ms
on Win7 and 10.206/11.076 ms on Win10; mapping is excluded and the work runs at
font resolution, not every frame. The frozen census executable is recorded by
size and SHA-256 in memory.md to distinguish it from concurrent feature builds.


Font resolution now reassembles Unicode graphemes across VT cells before choosing
a family: the pinned VT represents flag pairs, skin tones and ZWJ families with
multiple cell payloads. VT widths and selection positions are retained. The
host screen regression and actual VM images prove the joined glyphs render.
Text presentation additionally rejects color artwork after shaping, so VS15
hearts remain monochrome. Final inspected PNGs are
`build/emoji-candidates/win7.png` and `win10.png`; both include the England flag.

## ConPTY resize attribution and pinned sidecar experiment (2026-11-07)

`4538b9d` adds an opt-in, hash-pinned Microsoft ConPTY experiment and strict
10-run policy matrix; `a2ff785` extends the feature-gated loader/output trace
to interactive windows. Production stays on inbox kernel32, flags zero, with
no new resize policy. Binaries are unmodified test dependencies in build/ only.

Paired logical-row/byte-offset captures prove the loss mechanism: conhost emits
one scroll followed by an absolute-home repaint that advances its first row by
more than one. For example bytes 1552:1841 save N0015 via `CSI 40;1H LF`, then
`CSI H N0017` overwrites N0016 without saving it. All 25 missing rows in the
instrumented 215/240 capture are attributed to repaint intervals in
[tui-parity-2026-11-07.md](../research/tui-parity-2026-11-07.md). None of those last losses
occurs during synchronous local resize. These five-character lines never wrap;
column reflow is not the explanation for this fixture.

Strict passes: inbox baseline **0/10** (196–215 rows), reversed resize order
**0/10** (198–210), drain-before-resize **0/10** (204–219), disabled local reflow
**0/10** (199–214). Coalescing the entire drag until output finishes passes
**10/10**, but avoids intermediate child sizes and ends on growth; it does not
justify a bounded production debounce and is not installed. Blind screen
preservation would duplicate retained rows, so no such heuristic is installed.

Microsoft.Windows.Console.ConPTY **1.25.260930003** passes **10/10** with flags
0 and **10/10** with flag 2, all 240 numbers once in order. Its cmd flag probes
0/2/4/6 are identical (654 bytes); no distinct resize-quirk effect is observed.
Mode **9001** now appears, including with flags zero. Its 461-byte protocol
capture forwards alternate-screen transitions, combined mouse modes, DA/DSR
and OSC 2 that inbox's 554-byte capture omits/rewrites. Both forward the other
controlled advanced-protocol output. Native input receipt and real Claude/Codex
application compatibility are not certified by these output probes.

Both controlled Ctrl+L probes pass, as do both headless 107x31→102x31→100x31
probes after 100 output lines and `ls`/Ctrl+L twice: **BUG2:100:31:TOP:2**, no
negative-top exception. The actual foreground-window attempt on both libraries, after 100 lines and
866→830→816 px outer-width steps, completes at **88x28** with `GUI-DONE`, no
exception and no -14 in either raw trace. Bug 2 remains unreproduced.

The package is MIT, minimum Windows **10.0.17763.0**. x64 conpty.dll is
**119,608 bytes** and OpenConsole.exe **1,089,376 bytes**; package/file SHA-256
pins are in the ledger and fetch script. Feature-disabled executable size is
**3,585,536 bytes before and after** this task (zero growth), below 5 MB, with
Win7 imports passing. Isolated workspace lint/tests (including approved
goldens) and experiment-feature Windows clippy pass before implementation
commits; no golden or vendor source was edited. All measurements and paired
captures are under build/conpty-experiment/.

Recommendation: the modern package warrants an optional Windows 10+ sidecar
pilot with inbox fallback. Keep default flags zero. Shipping it by default
still needs real-TUI/native-input checks, particularly after mode 9001, and
Bug 2 remains unresolved unless the desktop attempt reproduces it. No binaries
are committed or shipped by this experiment.

## Native Windows packaging (2026-11-07)

ADR 0011 records the CRT-free console helper, native per-user installer and
reproducible portable ZIP / standalone-min outputs. `cargo xtask package` reuses
pinned font and modern ConPTY sidecars. The installer saves choices under HKCU,
creates a native shell shortcut, updates user PATH and broadcasts Environment
changes; its payload-free uninstaller preserves settings by default. The modern
console option is recommended and default on for build 17763+, suppressed on
older Windows, and can be disabled with `/noconpty`. Runtime loading belongs to
the separate ConPTY change.

`cargo xtask vm-package` uses Sal's interactive desktop token for installation
and registry checks, captures the native dialog, exercises the COM helper from
cmd and PowerShell, checks upgrade/config preservation and uninstall cleanup.
`cargo xtask vm-shells` adds pinned Win10 Git Bash (mintty/conhost) and Nushell
checks, including actual suffix resolution and bounded redirected boo output.
Detailed measurements and final guest results are in
[packaging acceptance](../history/packaging-acceptance-2026-11-07.md).
Standalone-full with uncompressed image-backed fonts, all-users installs and
signing remain pending. Approved rendering goldens are unchanged.

## Production optional ConPTY and Win32 input (2026-11-07)

ADR 0012 records the owner-approved optional Microsoft 1.25.260930003 sidecar,
recommended by the installer. `cargo xtask sidecar` writes pinned SHA-verified
x64 binaries and MIT notice under `build/sidecar/conpty/`. Runtime discovery is
restricted to executable siblings on build 17763+, with full-path DLL loading,
zero flags and kernel32 fallback on every startup error. `v7-conpty=auto` is the
default; `bundled` also permits fallback; `system` bypasses the sidecar. Diagnostic
messages identify the provider and fallback reason. Standalone-min remains one exe.

The pinned Ghostty mode table lacks 9001. A bounded stream observer, without
vendor changes, tracks DECSET/DECRST and resets. The new encoder preserves key
record metadata, sided modifiers/AltGr, repeat count and UTF-16 units. Existing
Ghostty encoding remains in use with the mode off. Unit tests cover dead keys,
Ctrl+C/Break distinction, modifiers/locks, surrogate pairs and fragmented mode
negotiation. In the first production VM matrix the native ReadConsoleInputW
fixture received all four exact records (Shift repeat/down, release, AltGr euro,
dead-key/no-character). It also received **mouse records** from SGR press/release.

First production matrix: Win10 optional sidecar strict storm **10/10**, all 240
rows once/in order; forced system **0/10**, retaining **196–211/240**. Inbox losses
are an explicit known limit, not accepted sidecar behavior. The expanded gate
also requires a separate success receipt for protocol/PowerShell probes before
accepting expected system storm failure. Final gate measurements follow in the
TUI evidence ledger. Actual Claude Code/Codex sessions, wrapped-line storms and
the owner's unreproduced PSReadLine Bug 2 remain open; these fixtures do not
certify those applications. Approved goldens and vendor source are unchanged.

ConPTY final gate evidence: `docs/research/tui-parity-2026-11-07.md` records both VM suites,
the expanded 10/10 sidecar versus 0/10 system storm matrix, exact native key and
mouse receipt, corrupt-DLL fallback, and **3,617,280-byte** standalone executable.
Required baseline smoke/CLI/desktop/render/import/size checks pass. Additional
sidecar desktop functional checks pass after correcting fixture focus/mouse-mode
assumptions. Expensive VT/grid/BMP captures now require `--diag-capture` so normal
statistics polling does not delay input. Light polling passes idle CPU and the
17 ms submission bound, but measured compositor completion is **42,984 us**,
exceeding the unchanged **35 ms** gate. That sidecar timing acceptance remains
open. Extra Win7 retries encountered the packaging test's foreground system-error
dialog; the light-poll Win7 retry passed. No threshold was relaxed and no approved
golden was changed.

## Voyager7 configuration namespace (2026-11-07)

The owner's namespace decision is implemented: `v7-bidi`, `v7-bidi-base` and
`v7-conpty` are the only Voyager7-only keys. All interaction keys belong to the
generated pinned Ghostty inventory. Defaults remain implicit, auto and auto.
Startup, validation, explanations, effective config output and `--docs` use the
new names, with no legacy aliases. Documented bidi CLI forms were renamed;
`--no-bidi` remains a developer override, and diagnostic/replay flags are unchanged.
ADR 0009 records how future equivalent Ghostty keys retain Ghostty semantics.

The shared extension inventory is used by startup and CLI classification.
`implemented_inventory_reserves_voyager7_namespace` tests both it and the
interaction inventory against generated Ghostty keys, requiring `v7-` exactly
for non-Ghostty keys and rejecting upstream collisions. Tests also check reset,
precedence and unknown-key behavior for the old names. A repository search
excluding vendor and build found old config names only in intentional rejection
tests and documentation explaining the migration. Approved goldens are unchanged.

Validation passed: `cargo xtask lint`, `cargo test --workspace`,
`cargo xtask size` (3,617,280 bytes), and `cargo xtask check-imports`.
`cargo xtask vm-cli` and `cargo xtask vm-smoke` passed on both Win7 and Win10,
including 46 replay fixtures per guest. These were the only VM tasks run for
this migration; no interactive desktop suite was run.

## ConPTY desktop timing comparison (2026-11-07)

Measurement only: `cargo xtask vm-desktop --only=win10 --conpty=alternating --runs=10` runs ten bundled/system pairs (ABAB); individual providers also accept `--conpty=bundled|system --runs=N`. Default invocation retains its two-VM gate and thresholds. Timing mode deploys the pinned sidecar into `C:\v7\w18`, selects the provider through an explicit config, checks the running child's module inventory, and removes the timing sidecar/config afterward. No installed Voyager7 files or product behavior changed.

Built from a clean export of **058ae53** plus only the xtask edits, excluding concurrent CLI work. The exact executable is retained at `build/vm-desktop/timing/measured-voyager7.exe`, SHA-256 `038f275040bf4f0a8f51007ca78a91df811df650709b74357f3005ec69466fe8`. All 20 requested providers matched the loaded-module observation; bundled retains `conpty.dll` only after successful startup.

All times below are milliseconds. Submission is receive → present-return. p90 uses nearest rank (ninth sorted sample of ten).

| Actual provider | Submit median / p90 / max | Compositor median / p90 / max | Latency pass | Full probe pass |
|---|---:|---:|---:|---:|
| bundled | 35.466 / 42.280 / 53.705 | 79.292 / 92.480 / 92.807 | 0/10 | 0/10 |
| system | 36.311 / 44.903 / 46.065 | 76.565 / 98.721 / 110.860 | 0/10 | 0/10 |

Stage **median / p90** durations, computed per run before aggregation (stage medians do not sum to the total median):

| Interval | Bundled | System |
|---|---:|---:|
| Receive → pipe write end | 0.115 / 0.166 | 0.385 / 2.193 |
| Pipe write end → output read end | 0.906 / 4.923 | 4.038 / 6.041 |
| Read end → publish | 0.001 / 0.001 | 0.001 / 0.001 |
| Publish → UI drain | 0.952 / 4.369 | 0.685 / 9.123 |
| UI drain → parse end | 0.018 / 0.027 | 0.004 / 0.005 |
| Parse end → dirty end | 0.317 / 0.332 | 0.313 / 0.678 |
| Dirty end → frame build end | 5.865 / 10.273 | 4.330 / 7.905 |
| Build end → paint start | 0.000 / 0.000 | 0.000 / 0.000 |
| Paint start → Present return | 23.283 / 31.373 | 21.803 / 27.152 |
| Present return → compositor diagnostic completion | 41.443 / 51.918 | 41.091 / 56.759 |

Host contention limits the result: start/end 1-minute load ranged **19.56–27.15 on 12 logical CPUs**. Starting-load medians were 23.63 bundled / 22.815 system. Win10 QEMU PID 91864 had `ps` lifetime CPU averages 47.1–47.6% (not per-run utilization). Every log records both readings before and after the probe. The owner's unrelated workloads continued; none were paused.

Bundled completion has a +2.727 ms difference of medians; paired bundled-minus-system differences have median +8.495 ms, with bundled slower in **6/10 pairs**. Its output arrives about 3.132 ms earlier at the median, while build and paint/Present are about 1.535 and 1.480 ms longer. The post-Present diagnostic interval is nearly equal (41.443 / 41.091 ms). The distributions overlap widely; these samples do **not establish a consistent bundled regression or an OpenConsole coalescing/frame-pacing cause**. Large delays occur in our frame/paint/Present path and the compositor bound for both providers, under substantial host load. A quiet, counterbalanced/randomized-order repeat and GPU/DWM tracing would be needed to resolve a small provider effect; physical scanout is still unmeasured. No gate or production scheduling policy was changed.

All 20 measured runs failed both the 17 ms submission and 35 ms compositor limits. Additional full-probe failures: three runs exceeded the all-Presents 50 ms assertion (two also exceeded the earlier maximum-Present assertion), and system pair 3 exceeded the mouse/null acknowledgment limit. No measured run had keyboard focus/clipboard failures.

Raw logs: `build/vm-desktop/timing/win10-{01..10}-{bundled,system}.log`. `runs.csv` records every original stage offset, derived interval, actual provider, host/QEMU readings and failures; `summary.json` records median/p90/max for every interval. Excluded logs are retained separately: `pilot/` (2, timing config initially shadowed the mouse fixture config), `search-affected/` (6, Search held foreground), `start-affected/` (1, Start flyout held foreground), and `before-load-metadata/` (12, restarted to satisfy per-run host metadata). Interrupted in-flight attempts are not samples. All ten reported pairs were collected afresh after both flyouts were dismissed and metadata was added.

Validation: clean-export `cargo xtask lint` and `cargo test --workspace` pass; main-checkout attempts initially hit concurrent CLI formatting/generated-data work. Win7 imports pass for the executable and both helpers. One final default `cargo xtask vm-desktop` invocation (no retries): Win7 **32 PASS / 0 FAIL**, submission **14.675 ms**, host load **18.33 → 25.83**; Win10 **51 PASS / 1 FAIL**, observed **system** provider, submission **39.287 ms**, compositor **65.929 ms**, host load **25.83 → 21.25**. The default Win10 desktop gate failed on timing only (submit 39.287 ms, compositor 65.929 ms), under host load 25.83 → 21.25 from unrelated owner workloads; all functional assertions pass. Default logs remain `build/vm-desktop/{win7,win10}.log`. The default gate is **not clean** and must be rerun under quiet conditions by the orchestrator. The owner explicitly approved committing this measurement-only change with the timing failures documented.

## Image protocol negotiation (2026-11-19)

Voyager7 identifies itself in XTVERSION and clears inherited terminal branding
that can cause clients to select an image adapter. The default build leaves Kitty
graphics queries unanswered and omits sixel from DA1.

Since 2026-11-21 it also exports its own identity, as Ghostty does:
`COLORTERM=truecolor`, `TERM_PROGRAM=Voyager7` and `TERM_PROGRAM_VERSION`.
No tool maps that name to an image adapter, so they still probe. `TERM` stays
unset on Windows. Without `COLORTERM`, Claude Code and Codex over SSH drew in
16 colours (pink mascot, no composer band).

When Kitty graphics support is added, re-test image preview in Yazi (and the other image-capable apps from docs/research/research-windows-tui-apps-2026-11-15.md) as an acceptance check.
