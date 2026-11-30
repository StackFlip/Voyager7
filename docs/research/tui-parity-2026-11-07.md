# Inbox ConPTY TUI investigation, 2026-11-07

This is an evidence ledger, not a certification that Claude Code or Codex works.
The owner VM is Windows 10 19045.6456. Win7 has no Backend. The executable now supports
an optional Microsoft ConPTY sidecar on build 17763+, with kernel32
fallback and flags zero (ADR 0012). The earlier sections below retain W27
measurement history; the production follow-up records the new implementation.

## Reproduction and artifacts

`cargo xtask vm-tui` runs the shared replay and selection checks on both guests,
then ConPTY probes on Win10. Output artifacts are pulled to `build/tui-*.txt`.
`trace` records bytes received from ConPTY; `grid` records Ghostty's logical
screen and history. The diagnostic desktop snapshot with `--diag-capture` additionally writes
`.vt.txt`, `.screen.txt` and `.bmp` beside `--diag-file`, capturing VT state,
renderer input and GPU output together. These files are diagnostic artifacts,
not approved goldens.

The controlled PowerShell probe uses `powershell.exe -NoLogo -NoProfile`, changes
to `C:\Users\Sal`, runs `ls`, sends Ctrl+L twice, and repeats after changing both
width and height. The child reports `SIZE:80:24:TOP:2` after settling. Before the
resize-policy correction this probe passed without reproducing the owner's
`ArgumentOutOfRangeException`. An earlier probe incorrectly listed System32
and checked only for absence of an exception before the listing finished; that
sample is discarded. The current probe requires the child's size marker.

## Flags

Prior art read locally: microsoft/terminal `188822fa51dba7e11b64801483f4909db5fd020a`.
Immediately before `450eec48d`, TerminalConnection initialized flags with the
resize quirk, and winconpty translated bit 2 into `--resizeQuirk`. The current
checkout removed that behavior. This is version-specific prior art, not a
contract for inbox conhost. No source was copied.

On the actual inbox API, creation succeeds for flags 0, 2, 4 and 6. Independent
cmd probes send `echo FLAG-MARKER`, resize 80x24 to 72x20, and capture output.
All four captures are 331 bytes, have the same marker count (four, including
repaint), and none requests mode 9001. This proves neither quirk suppression nor
Win32-input negotiation on this host. Production flags remain zero. No Windows
build gate was invented from successful API return values.

## Feature ledger

“Local” means Voyager7 or its pinned VT engine implements the feature. This is
separate from transport through conhost and from a particular application's use.
A blank proof is recorded as unverified, not inferred from the library name.
The native mouse/paste evidence below comes from the existing `vm-desktop`
fixture, documented in `plan-2026-11-06-status.md`.

| Feature | Voyager7 implementation | Inbox 19045 end-to-end evidence / gap attribution |
|---|---|---|
| Alternate screen | Ghostty mode 1049; alternate-screen layout stays LTR | Shared replay tests resize an alternate screen and restore primary history. Native application transport needs the protocol capture; real TUI not certified. |
| Bracketed paste | Mode 2004 and bounded paste encoder | Existing desktop fixture: mode request consumed by conhost; submitted bracket framing is stripped before native ReadFile. Transport limitation; byte submission tested separately. |
| Focus 1004 | Window focus routing and encoder | Local encoder tested. Native receipt unverified; protocol capture checks request propagation only. |
| Synchronized output 2026 | Public mode/callback, live presentation hold and one-second safety timeout | Both providers forward boo frame brackets; headless mode lifecycle passes. Exact pre-hold snapshot and resize semantics remain limited; see installed-build follow-up. |
| Kitty keyboard | Ghostty encoder and mode negotiation | Native receipt and mode negotiation unverified. Do not equate encoder support with Windows input-record fidelity. |
| Modifiers / key encoding | Win32 translation through Ghostty encoder | Existing host keyboard tests and desktop Ctrl+C/paste checks. Complete modifier combinations and native TUI receipt remain unverified. |
| OSC 8 | VT engine stores hyperlink metadata | Voyager7 has no hyperlink activation UI. Transport also needs verification. |
| OSC 52 | Clipboard policy callbacks implemented | Direct VT tests cover reads and writes. Inbox propagation is a separate question; no end-to-end clipboard success claimed. |
| 24-bit color | RGB VT styles and D3D11 colors | Existing CPU/GPU render checks prove local drawing. Controlled protocol capture tests conhost rewriting; exact native RGB fidelity not yet certified. |
| Mouse modes | All exposed Ghostty mouse encodings and wheel routing | Native fixture received neither SGR nor legacy mouse reports as console records. Transport limitation established; pipe bytes are correct. |
| Cursor shapes | VT shape read into frame | Local render support. Native sequence propagation needs protocol capture. |
| Title | VT title stored | Voyager7 does not apply changing VT titles to its Win32 window. Local gap regardless of transport. |
| DA / DSR | Ghostty replies drained to Backend | ConPTY smoke and PowerShell exercise response plumbing; exact native request/reply transparency remains unverified. Conhost may answer queries itself. |
| Resize notification | ResizePseudoConsole called with the new grid | PowerShell reports settled dimensions. Shared replay verifies preservation; live numbered-line storm checks the stronger history invariant. POSIX SIGWINCH delivery is not the Windows contract. |

Actual Claude Code feature use cannot be established from “uses Ink”: Ink's
focus navigation API is not DEC focus reporting, and optional library protocols
need not be enabled by the application. The [Ink documentation](https://github.com/vadimdemedes/ink)
documents terminal-size updates and optional alternate-screen/keyboard/paste
behavior, but this investigation has no pinned Claude binary/source trace.
Likewise, a Codex build and its crossterm backend must be pinned before claiming
which protocols it enables on Windows. Application-version-specific use remains
an open part of this investigation, not a completed feature inventory.

## Scope and unresolved proof

The three owner screenshots are not themselves sufficient to identify a faulty
layer. The selection failure was reproduced exactly (`Corpo` versus
`Corporation.`). A separate deterministic resize regression proves that the old
Ghostty policy retrieves a history row that ConPTY cannot retrieve; disabling
`RESIZE_PULL_SCROLLBACK` aligns the growth policy. It does not by itself prove
that all owner-visible corruption or the PSReadLine exception is fixed.

The renderer resets its complete Frame/cache on grid resize. The new diagnostic
triplet permits direct comparison on a failing desktop run, but automated
post-resize GPU-versus-grid equivalence is still outstanding. Approved goldens
were not edited. A real offline Ink/ratatui application has not been certified.

## Measured protocol capture

`build/tui-protocols.txt` (554 bytes) is a noninteractive PowerShell process
writing a controlled VT fixture through Console.Write. The host forwards the
2004, 1004 and 2026 mode requests, kitty `CSI >1u`, OSC 8 and OSC 52, exact RGB
`38;2;13;57;91`, cursor `CSI 5 q`, and rewrites OSC 2 title into OSC 0. Thus inbox
19045 does **not** universally swallow these protocols: client console modes
and output paths matter. This contradicts any blanket inference from the older
native mouse fixture. Input receipt, application handling, and rendering hold
still need separate end-to-end assertions.

The short-lived alternate-screen transition, combined mouse-mode request and
DA/DSR queries do not appear in that capture. Since the alternate screen is
entered and left within one output batch, buffering/coalescing is a competing
explanation; absence alone does not prove lack of sustained alternate-screen
support. Query replies were not read by this output-only fixture.

`where.exe codex`, `where.exe claude` and `where.exe node` all report no matching
files in the guest-agent environment. No real offline TUI was run. This checks
that environment's PATH, not every installed-user directory.

## Live stress result

The first strict ConPTY run failed: only **206 of 240** numbered rows survived
in Ghostty's screen plus history. Missing examples: N0002, N0006, N0009,
N0022, N0025 and N0029. The test runs without a renderer and with history pull
already disabled. Therefore this is a separate state/transport failure; the
history-growth correction is insufficient. `vm-tui` deliberately returns failure
on missing, reordered or duplicate numbered rows. This remains an open bug,
not a passing stress gate. The final run is recorded in the status document.

A second strict run retained 213/240 rows. All 240 numbered strings are present
in the raw ConPTY trace (`build/tui-numbered-trace.txt`), including the rows
missing from the final grid. This narrows the remaining defect to integration
of the resize/repaint stream with VT state: pipe transport did not drop these
numbers, and no renderer was instantiated. The exact lost-row set varies with
scheduling; the ground-truth invariant reliably reports the failure rather than
approving a screenshot.

## Follow-up: resize/repaint attribution and sidecar experiment

The opt-in `conpty-experiment` Cargo feature adds `--tui-experiment`,
`--policy baseline|reverse|drain|defer|no-reflow`, `--quirk` and
`--conpty-library C:\v7\conpty\conpty.dll` to the stress entry point.
The DLL path affects diagnostic children only. Production still uses kernel32,
flags zero and the existing resize policy. No vendor source or golden changes.
Build with `cargo build --release --target x86_64-pc-windows-gnu -p voyager7
--features conpty-experiment`; fetch with `python3 scripts/fetch-conpty-experiment.py`.
Run the matrix with `flock build/vm.lock python3 scripts/run-conpty-experiment.py`.
The script uses win7vm.py, not a nested xtask VM lock. Experiment exit zero means
measurements completed; `results.txt` contains the strict per-run verdicts.
Each storm checks full vector equality, including duplicates, order and stale rows.
Run zero additionally logs logical rows before/after every resize and drain,
with offsets into the paired trace. Instrumentation changes scheduling; the
other nine runs omit these intermediate dumps.

### Dependency pin (measurement only)

[Microsoft.Windows.Console.ConPTY 1.25.260930003](https://www.nuget.org/packages/Microsoft.Windows.Console.ConPTY/1.25.260930003)
is MIT licensed, Microsoft copyright, and declares Windows **10.0.17763.0** as
its minimum. The downloaded package's own nuspec confirms both facts. Files
are unmodified and confined to build/ locally and C:\v7\conpty on the test VM.
Nothing is bundled or shipped. The fetch script rejects a package hash mismatch
before extracting either file.

| Artifact | Bytes | SHA-256 |
|---|---:|---|
| nupkg | 1,763,391 | `02b07b349af66d801159bdf9e440d4a1ce78bb951f37fc8609731665afdae7ee` |
| x64 conpty.dll | 119,608 | `feeef341d891643c62d30b6b07800bc70f0bc148f44cb8c3bee84aa557ae805a` |
| x64 OpenConsole.exe | 1,089,376 | `3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586` |

The DLL exports `ConptyCreatePseudoConsole`, `ConptyResizePseudoConsole` and
`ConptyClosePseudoConsole` (see the package header). These differ from kernel32's
unprefixed names. The feature-gated loader resolves the correct names and owns
the module until the console and reader/waiter threads close.

### Mechanism, demonstrated without rendering

Artifacts: build/conpty-experiment/inbox-baseline/{events.txt,storm-0-trace.txt,
storm-0-grid.txt}. `scripts/analyze-conpty-loss.py` attributes every missing
number to its last disappearance, retaining before/after rows and the complete
byte interval in build/conpty-experiment/loss-evidence.txt. Older traces did not
record resize boundaries; assigning their exact losses to a particular local
resize would be speculation. This new paired capture provides that evidence.

One concrete sequence (half-open offsets in storm-0-trace.txt):

1. Before bytes **1552:1841**, the 40-row active screen begins N0015, N0016,
   N0017; history ends at N0014 (with the already-lost N0011 absent).
2. Conhost emits `ESC[25l ESC[40;1H LF ESC[H N0017 ESC[K CR LF N0018 ...`.
   `CSI 40;1H` puts the cursor on the last row. The single LF scrolls exactly
   one row, saving N0015 into history.
3. `CSI H` returns to row one, where N0016 now lives. Printing N0017 overwrites
   N0016; the remaining repaint replaces the viewport using CR/LF and EL.
4. After this interval history ends at N0015, active begins N0017, and N0016
   never returns. Its earlier bytes arrived intact. This is a logical VT loss.

Another interval, **1384:1524**, begins `N0021 CR LF ESC[25l ESC[H N0012
ESC[K CR LF N0013 ...`. Active began N0010,N0011; the first CR/LF saves N0010,
then the absolute repaint overwrites N0011 with N0012. Missing rows can therefore
occur with or without an explicit last-row CUP in the repaint.

The local resize and conhost repaint disagree on the active origin. A repaint
that advances by more rows than its emitted scroll operations preserves removes
the intervening active rows. These five-character lines never wrap at any tested
width (minimum 48), so **column reflow cannot explain this numbered fixture**.
Height changes, cursor state and asynchronous output around the resize are
sufficient. This does not establish conhost's private buffer implementation,
and does not certify long wrapped lines or explain all real-TUI behavior.
Blindly saving the entire screen before repaint would duplicate the many rows
that the repaint retains; content-overlap heuristics would also misclassify
legitimate repeated lines. Neither policy is installed in production.

Every missing row in this instrumented run (215/240 retained) is attributed
below. No row disappears during the synchronous local resize itself; each last
removal occurs while consuming the listed repaint bytes. The paired event log
provides the complete before/after screen and history for each interval.

| Lost rows | Trace byte interval |
|---|---|
| N0011 | 1384:1524 |
| N0016 | 1552:1841 |
| N0031, N0032 | 2433:2719 |
| N0049 | 2775:2915 |
| N0055, N0056 | 2936:3232 |
| N0075, N0076, N0077 | 3869:4162 |
| N0095 | 4204:4358 |
| N0102, N0103, N0104 | 4393:4703 |
| N0126, N0127, N0128 | 5354:5654 |
| N0160, N0161, N0162 | 5941:6251 |
| N0167 | 6321:6616 |
| N0195, N0196, N0197, N0198 | 6977:7277 |

Byte prefixes for those same intervals (Python byte-literal notation; `\x1b`
is ESC, `\r` is CR, `\n` is LF). The prefix includes the scroll and/or
absolute-home repaint that removes the rows listed above.

- 1384:1524: `b'N0021\r\n\x1b[25l\x1b[HN0012\x1b[K\r\nN0013\x1b[K\r\nN0014\x1b[K\r\nN0015\x1b[K\r\nN0016\x1b[K\r\nN0017\x1b[K\r\nN0018\x1b[K\r\n'`
- 1552:1841: `b'\x1b[25l\x1b[40;1H\n\x1b[HN0017\x1b[K\r\nN0018\x1b[K\r\nN0019\x1b[K\r\nN0020\x1b[K\r\nN0021\x1b[K\r\nN0022\x1b[K\r\nN0023\x1b[K\r'`
- 2433:2719: `b'\nN0050\r\nN0051\r\x1b[25l\x1b[30;1H\n\x1b[HN0033\x1b[K\r\nN0034\x1b[K\r\nN0035\x1b[K\r\nN0036\x1b[K\r\nN0037\x1b[K\r\nN0038'`
- 2775:2915: `b'\x1b[25l\x1b[HN0050\x1b[K\r\nN0051\x1b[K\r\nN0052\x1b[K\r\nN0053\x1b[K\r\nN0054\x1b[K\r\nN0055\x1b[K\r\nN0056\x1b[K\r\nN0057\x1b['`
- 2936:3232: `b'\nN0066\r\nN0067\r\x1b[25l\x1b[40;1H\n\x1b[HN0057\x1b[K\r\nN0058\x1b[K\r\nN0059\x1b[K\r\nN0060\x1b[K\r\nN0061\x1b[K\r\nN0062'`
- 3869:4162: `b'\nN0094\r\nN0095\r\nN0096\r\x1b[25l\x1b[30;1H\n\x1b[HN0078\x1b[K\r\nN0079\x1b[K\r\nN0080\x1b[K\r\nN0081\x1b[K\r\nN0082\x1b[K'`
- 4204:4358: `b'N0103\r\nN0104\r\nN0105\r\n\x1b[25l\x1b[HN0096\x1b[K\r\nN0097\x1b[K\r\nN0098\x1b[K\r\nN0099\x1b[K\r\nN0100\x1b[K\r\nN0101\x1b'`
- 4393:4703: `b'\nN0113\r\nN0114\r\nN0115\r\x1b[25l\x1b[40;1H\n\x1b[HN0105\x1b[K\r\nN0106\x1b[K\r\nN0107\x1b[K\r\nN0108\x1b[K\r\nN0109\x1b[K'`
- 5354:5654: `b'\nN0145\r\nN0146\r\nN0147\r\x1b[25l\x1b[30;1H\n\x1b[HN0129\x1b[K\r\nN0130\x1b[K\r\nN0131\x1b[K\r\nN0132\x1b[K\r\nN0133\x1b[K'`
- 5941:6251: `b'\nN0171\r\nN0172\r\nN0173\r\x1b[25l\x1b[40;1H\n\x1b[HN0163\x1b[K\r\nN0164\x1b[K\r\nN0165\x1b[K\r\nN0166\x1b[K\r\nN0167\x1b[K'`
- 6321:6616: `b'N0185\r\nN0186\r\nN0187\r\nN0188\r\nN0189\r\n\x1b[25l\x1b[HN0168\x1b[K\r\nN0169\x1b[K\r\nN0170\x1b[K\r\nN0171\x1b[K\r\nN0'`
- 6977:7277: `b'\nN0214\r\nN0215\r\nN0216\r\nN0217\r\x1b[25l\x1b[30;1H\n\x1b[HN0199\x1b[K\r\nN0200\x1b[K\r\nN0201\x1b[K\r\nN0202\x1b[K\r\nN'`

### Measured policy results

| Backend / diagnostic policy | Strict passes | Retained rows, min–max |
|---|---:|---:|
| Inbox, VT resize then ConPTY (baseline) | 0/10 | 196–215 |
| Inbox, ConPTY then VT resize | 0/10 | 198–210 |
| Inbox, drain one tick before VT/ConPTY resize | 0/10 | 204–219 |
| Inbox, disable wrap/reflow around local resize, restore mode | 0/10 | 199–214 |
| Inbox, defer all intermediate resizes until output completes | 10/10 | 240–240 |
| Microsoft 1.25.260930003, baseline, flags 0 | 10/10 | 240–240 |
| Microsoft 1.25.260930003, baseline, flags 2 | 10/10 | 240–240 |

Deferral coalesces the drag to its final 70x40 size after five seconds of pumping;
it does not exercise intermediate child sizes. The final height is a growth
from 24. This is an upper-bound experiment on avoiding repaint, **not evidence
that a bounded production debounce is safe**. It postpones application resize
notification and does not prove a final shrink during sustained output. No
production deferral is retained. The ordering and pre-drain candidates also
remain diagnostic only because they fail the strict invariant.

All experiment invocations first pass the existing shared deterministic replay,
word-selection and alternate-screen checks. Production policies, public VT
options and approved image goldens are unchanged.

### Protocol comparison

The Microsoft package capture is **461 bytes**, compared with **554** inbox
bytes. Newer ConPTY starts with `ESC[1t ESC[c ESC[?1004h ESC[?9001h` and forwards
the fixture in its original order, including `?1049h/l`, combined
`?1000;1006h`, `CSI c`, `CSI 6n` and **OSC 2**. Those short-lived transitions,
mouse request and queries were absent from the inbox fixture, whose title was
rewritten to OSC 0. Both forward 2004, 1004, 2026, kitty `>1u`, OSC 8, OSC 52,
exact RGB and cursor shape. Mode **9001 is requested by newer ConPTY, absent
from inbox**. Output propagation alone does not prove Win32 input-record
encoding, native application mouse delivery, clipboard UI or synchronization
hold in Voyager7.

Newer numbered output is ordinary `N0001 CR LF N0002 CR LF ...`, with initial
DSR/CUP negotiation, rather than inbox's repeated viewport repaint. This
observable stream difference explains why the strict numbered test now passes;
it is not a claim about the internals of Microsoft's binaries.

Newer flags 0,2,4,6 each create successfully. All four cmd/resize/cls captures
are **654 bytes**, SHA-256
`a38f11ea92b316f3c92306b0905e9f254fa5491ddd3526cdbb78a63e27ca6784`.
Thus this probe finds **no distinct resize-quirk effect**, and mode 9001 is
requested even with flags zero. Inbox captures in this measurement are 524,
554,524,524 bytes respectively; batching differs from the older 331-byte
capture, so byte identity is not reasserted for inbox. No distinct feature
activation or mode 9001 request is observed for inbox.

### PSReadLine results and executable gates

Both libraries pass the original controlled Ctrl+L sequence, producing
`SIZE:80:24:TOP:2`. Both also pass the headless closer reproduction: start at
107x31, emit 100 lines, resize through 107→102→100 columns at height 31,
then `ls`, Ctrl+L, Ctrl+L. Both report **BUG2:100:31:TOP:2**, without
`ArgumentOutOfRangeException`. These columns approximate 866→830→816 px with
8 px cells and horizontal padding; they are not an actual window measurement.

The feature-disabled executable is **3,585,536 bytes** both before and after
this task's experiment code against its parent tree (zero size growth), below
5,000,000. Win7 import checking passes. Isolated `cargo xtask lint`,
`cargo test --workspace` (including approved goldens), and feature-enabled
Windows clippy pass. Concurrent checkout changes are excluded from isolated
commit checks; shared checks also passed before the subsequent unrelated
installer work began.

### Actual foreground-window Bug 2 attempt

`scripts/conpty-gui-bug2.ps1` runs in Sal's interactive session via a temporary
InteractiveToken scheduled task (Voyager7ConptyBug2, deleted after the run).
The task starts one feature-enabled Voyager7 window at a time, verifies
foreground activation before sending input, starts ordinary `powershell.exe`
with its interactive profile, changes to C:\Users\Sal, prints `1..100`, then
sets actual outer window sizes **866x580 → 830x580 → 816x580 px**, with 500 ms
between steps. It queries `$Host.UI.RawUI.WindowSize`, runs `ls`, sends Ctrl+L
and Ctrl+L one second apart, then executes `echo GUI-DONE`. Only the windows
started by the probe are terminated afterward. Raw Backend output is captured
with the feature-only `--diag-output` switch.

**Inbox and newer ConPTY both completed**. Their queried final grid was
**88x28**, so the reproduction was genuinely outside 80x24; the default font's
cell size differs from the headless approximation. Both traces contain the
1..100 output, the directory listing and the executed `GUI-DONE` marker.
Neither contains `ArgumentOutOfRangeException` or `-14`. Artifacts:
build/conpty-experiment/gui-{inbox,new}-trace.txt (3,196 / 6,252 bytes),
gui-log.txt and gui-run.log. This is one actual-window attempt per library,
not a statistical Bug 2 reliability claim. Owner Bug 2 remains unreproduced.

### Owner comparison and recommendation

| Measurement | Inbox 19045.6456 | Microsoft 1.25.260930003 |
|---|---|---|
| Strict live storm, flags 0 | 0/10, 196–215 rows | 10/10, all 240 once/in order |
| Strict live storm, flag 2 | Not remeasured (older flag probe only) | 10/10, all 240 once/in order |
| Controlled PSReadLine Ctrl+L twice | Pass, no exception | Pass, no exception |
| Foreground 866→830→816 px + prior output + ls/Ctrl+L twice | Completes at 88x28, no exception | Completes at 88x28, no exception |
| Flags 0/2/4/6 | Accepted; no distinct feature activation observed | Accepted; 654-byte identical captures, no distinct quirk effect |
| Mode 9001 | Absent | Requested with flags zero |
| Protocol fixture | 554 bytes, partial/coalesced/repainted | 461 bytes, all requested output sequences forwarded |
| Extra packaged files | None | DLL 119,608 B + host 1,089,376 B = 1,208,984 B |
| Minimum / license | Installed OS component | Windows build 17763 / MIT |
| Standalone executable impact | Baseline 3,585,536 B | Zero growth with experimental feature disabled |

Recommend an **optional modern-ConPTY sidecar pilot** on build 17763+, with
inbox fallback and flags zero. The measured resize improvement is decisive for
this fixture, and output passthrough is stronger. It does not certify real
Claude/Codex sessions, native mouse delivery, or full input fidelity after mode
9001. Those checks should precede making the sidecar the default. No binaries
are committed or shipped, and no production fallback/loading policy is added.
The inbox resize-loss bug remains open; the proposed local ordering, drain and
no-reflow changes do not repair it. Bug 2 remains open and unreproduced.

## Production follow-up (ADR 0012)

The owner approved an optional sidecar, recommended in the installer. The loader
now tries both executable-directory siblings on build 17763+, with full-path
LoadLibraryExW, prefixed exports and module ownership through console teardown.
Every sidecar startup failure falls back to kernel32. Diagnostics identify the
provider and the fallback error. `v7-conpty=auto|bundled|system` defaults auto;
bundled also permits fallback. The production flags remain zero.

`cargo xtask sidecar` produces verified x64 binaries and MIT notice in
`build/sidecar/conpty/`, alongside the existing fonts directory. The old Python
fetch entry point delegates to it. The experiment feature only controls explicit
path overrides and output tracing; shipping loading is unconditional.

The pinned public Ghostty C API exposes a mode query but no 9001 mode entry.
Our bounded stream observer tracks DECSET/DECRST 9001 across chunks and ignores
control strings, cancellation and resets. Mode-on keys use our implementation
of Microsoft's public six-field protocol, including release, scan code, UTF-16,
repeat count and sided modifiers. Mode-off uses the unchanged Ghostty encoder.
Host tests cover Shift/locks, Ctrl, AltGr, dead keys, Unicode surrogate pairs,
Ctrl+C versus Ctrl+Break, insufficient capacity and fragmented negotiation.
Native VM proof and final gate measurements are recorded below after execution.


### Production acceptance measurements

The first production matrix and expanded matrix each pass **10/10** sidecar
storms. The expanded system matrix passes **0/10**, retaining **197–212/240**;
its protocol, flag and both PSReadLine probes pass independently. The matrix
requires a fresh `tui-probes.txt` PASS receipt, so a non-storm failure cannot be
accepted as expected inbox loss. Artifacts: `build/tui-{auto,system}-results.txt`,
`build/tui-{auto,system}-probes.txt`, `build/production-vm-tui-final.log`.

`build/tui-native.txt` reports **KEYS exact PASS** and **MOUSE received**. The
CRT-free fixture compares actual ReadConsoleInputW records against four expected
records: Shift+A down with repeat 3, A release, AltGr+euro, and a dead key with
Unicode zero. It checks virtual key, scan code, Unicode, down/up, repeat and
control-state fields. Mouse records now arrive through modern ConPTY; the older
inbox fixture did not receive them. The standalone sidecar smoke also passes
encoded input, output, child exit and failed-child cleanup. A corrupt-DLL check
reports fallback error **0xc1** and passes through kernel32. Win7 with both real
sidecar files present reports ConPTY unavailable and remains usable.

| Required gate | Win7 | Win10 |
| --- | --- | --- |
| vm-tui shared replay/selection | Pass | Pass |
| vm-tui optional sidecar | Unsupported OS | 10/10 strict storms; exact native keys and mouse received |
| vm-tui forced system | No Backend | 0/10 strict storms, known inbox limit; other live probes pass |
| vm-smoke | Pass, 46 replays | Pass, 46 replays; system and separate sidecar smoke pass |
| vm-cli | Pass | Pass |
| vm-desktop (original system suite) | Pass | Pass |
| vm-render | Pass | Pass |
| check-imports | Pass | Same CRT-free Win7-compatible executable |

`cargo xtask lint`, feature-enabled Windows clippy, and `cargo test --workspace`
(with `RUST_TEST_THREADS=1`) pass. The approved host goldens remain identical;
no approved golden or vendor file was modified. `cargo xtask size` reports
**3,617,280 bytes**, below 5,000,000; the optional binaries add 1,208,984 bytes
outside standalone-min.

Additional sidecar desktop testing exposed fixture assumptions: focus can arrive
before paste, mode 1003 can remain enabled after mode 1000 is disabled, and Ctrl+C
now uses a Win32 record instead of a literal ETX at the pipe boundary. The fixture
now waits for the paste payload, disables all three tracking modes for local
selection checks, and recognizes the exact Ctrl+C record. All functional sidecar
clipboard/selection/mouse checks then pass. Additional timing acceptance remains
open. Polling statistics previously also synchronously captured the VT/grid/BMP
triplet on every query. That readback/file work interfered with timing: the
sidecar's output was published in 0.36 ms but not drained until about 15 ms.
Triplet captures now require explicit `--diag-capture`; ordinary `--diag-file`
statistics stay cheap. With light polling, the measured drain is **2,518 us**,
submit **14,514 us** (passes 17 ms), idle CPU and all functional checks pass,
but compositor completion is **42,984 us** (fails 35 ms). The fixture also now
posts a physical X down/up with VK/scan metadata rather than a standalone
WM_CHAR. No threshold was relaxed. Artifact:
`build/production-desktop-light-poll.log`. Earlier heavy-capture runs counted
one 15.625 ms CPU quantum during idle and measured 24,105 / 57,937 us submit /
compositor completion. These failures are retained, not relabeled as passes.
Win7 extra retries were obstructed by a packaging-test `Setup.exe - System
Error` foreground dialog; the original system run and the light-poll Win7 retry
passed. The **sidecar desktop compositor timing gate remains open**.

Real Claude Code/Codex sessions and wrapped-line storms remain unverified. The
owner's PSReadLine Bug 2 remains unreproduced, despite both headless probes
passing. Title application and hyperlink activation remain separate parity gaps.
The subsequent installed-build follow-up adds synchronized-output presentation hold.

## Installed-build follow-up: PSReadLine colors, boo and synchronized output

All work below used the guest agent in session 0. No interactive desktop was
captured, driven, or used for process termination. No approved golden changed.

### PowerShell 5.1 gray cells: narrow owner-approved compatibility

`voyager7 --conpty-smoke --color-probe` starts headless PowerShell with each
production `Preference::Bundled` / `Preference::System` selection (the same
providers selected by `v7-conpty=bundled|system`), types `abc`, three DEL keys,
and `Get-Chi<Tab>`. It pumps terminal query replies. Committed raw captures are
`crates/v7-vt/tests/traces/psreadline-{bundled,system}.bin`; originals are also
under build/win10-color-*.bin. Win7 writes color-unavailable.txt: neither ConPTY
nor the future Scraper/Hook backend exists there. It cannot reproduce a live
PowerShell rendering problem in this version.

Bundled backspace bytes include:

```text
ESC[1;25H ESC[93m ab ESC[37m ESC[40m SPACE ESC[0m
hex of the background + erased cell: 1b 5b 34 30 6d 20
```

Inbox instead emits a default reset (`ESC[m`), CUP and three plain spaces.
Bundled completion emits `ESC[93mGet-ChildItem ESC[37m ESC[40m ESC[0m`;
subsequent erased/default-token cells can therefore retain palette zero. The
trace replay asserts palette-zero cells after deletion, while the inbox replay
has none. An independent minimal replay proves explicit SGR 40 still selects
palette zero. With Ghostty's palette this is #1D1F21, distinct from default black.

The proposed legacy-attribute diagnosis is **not the root cause**. Microsoft's
[removal of its PowerShell color shim](https://github.com/microsoft/terminal/pull/17666)
explains that old PSReadLine emits explicit VT 37/40 for default colors. Modern
VT passthrough intentionally stopped translating those bytes; Windows Terminal
has the same old-PSReadLine problem. The [follow-up API removal](https://github.com/microsoft/terminal/pull/17685)
confirms that the special remapping API disappeared. These are factual references;
no Microsoft implementation was copied. Changing startup fill attributes cannot
turn already explicit VT SGR into a default-color request.

The owner approved a narrow compatibility rewrite: with the bundled provider
actually active, exactly `ESC[37m ESC[40m` (adjacent, without the illustrative
space) becomes `ESC[39;49m`. `v7-legacy-default-colors = false` disables it;
true is the default and empty resets to true. System fallback never rewrites.
Combined `ESC[37;40m`, lone 37/40 and other colors remain exact. A ten-byte
bounded filter carries only potential pair prefixes across drains and flushes
incomplete prefixes at EOF, without allocations. This deliberately also affects
an application's intentional use of that exact separate pair. Updating old
PSReadLine remains an alternative. Raw committed traces remain unchanged.

Replay tests assert no palette-zero background after deletion and completion
with compatibility enabled, and retain the original raw-byte palette-zero test
for disabled behavior. Unit tests cover all pair splits, bytewise input,
nonmatching SGR, overlapping candidates and EOF prefixes.

Acceptance: headless Win10 captures in `build/colors-p1-{true,false}-{bundled,system}.bin`
show bundled enabled: 868 bytes, zero raw pairs and 15 default pairs; disabled:
898 bytes, 15 raw pairs and zero default pairs. Both system captures have zero
pairs. No interactive desktop was driven or captured. Lint, workspace tests,
Win7 import check, vm-smoke (46 replays per guest) and vm-cli both guests pass.
Standalone-min: **3,629,056 bytes**. Gate logs: `build/colors-p1-*.log` (CLI final
run is `colors-p1-cli-final.log`).

### Boo playback and DEC private mode 2026

The pinned art's span boundaries now survive generation as one-byte on/off
markers (1 and 2) in zlib data: 1,016,026 decompressed / 70,956 compressed bytes.
The [upstream player](https://raw.githubusercontent.com/ghostty-org/ghostty/main/src/cli/boo.zig)
confirms default-colored body and palette-index-4 blue outlines. Only factual
style choices and the already credited MIT artwork are reused; the player is ours.

Console playback hides the cursor, installs a cooperative Ctrl+C/Break handler,
consumes console Escape input, and restores cursor size/visibility/position,
attributes and output mode on scoped exit. VT-capable consoles receive one
bounded WriteConsoleW frame with SGR 34/39 and `?2026h/l`; short writes retry.
Delayed newline auto-return avoids immediate right-margin wrapping. Win7 uses
one WriteConsoleOutputW rectangle with per-cell blue attributes. Redirected output
still gets one finite undelayed plain cycle, with markers/escapes absent.

The old player split frames into 4096-unit writes, moved the cursor separately,
and slept 33 ms after writing. Playback now requests 1 ms timer resolution only
while interactive (balanced timeBeginPeriod/timeEndPeriod, dynamically loaded
from System32), and subtracts write time from its 33,333 us frame interval.
The timer is especially relevant on these guests: the first new-player capture
without it still averaged 46.9–47.8 ms per frame.

Eight-second headless Win10 captures measure read-arrival timestamps at CUP
frame starts (old) or synchronized-frame ends (new), with 1 ms polling. These
are output delivery measurements, not physical presentation or DWM timings.

| Provider | Before frames / mean / p95 ms | After frames / mean / p95 ms |
| --- | --- | --- |
| Bundled | 167 / 47.345 / 62.281 | 229 / 34.519 / 47.056 |
| Inbox | 168 / 47.249 / 59.467 | 229 / 34.504 / 47.204 |

Both providers forward all **229 matching 2026 start/end pairs** in the new
capture. Inbox's old stream arrived in 330 nonempty reader batches for 168 frames;
the new stream had 230 batches for 229 frames, including startup. Batching is
consistent with mid-frame exposure before, but does not independently prove
conhost's internal flush boundaries or physical tearing. Atomic writes reduce
that exposure; render hold makes presentation safe across fragmented reads.
Artifacts: build/boo-{before,after}-{bundled,system}.{bin,times},
build/bugs-pacing-summary.json and build/bugs-pacing.log. Reproduce using
`--conpty-smoke --boo-pacing`, with C:\v7\boo-{before,after}.exe.

Voyager7 now holds live window presentation while public C API mode 2026 is
active. Backend parsing and replies continue and dirty state is retained. A
render-hold callback generation detects release/restart within one read; repeated
sets do not extend the hold. A window timer wakes an otherwise blocked loop and
clears the mode through public option 34 after **one second**, matching the pinned
Ghostty safety bound. Release presents accumulated changes. The last submitted
frame remains visible during hold; it does not capture an intermediate frame
immediately before DECSET when that frame and DECSET arrive in the same batch.
Grid/window resize is deferred during a hold until release/timeout. These two
presentation details remain narrower than upstream's full snapshot semantics.

`render_hold.rs` tests fragmented set, duplicate set, paired release, timeout
mode reset, RIS and terminal resize. The session-0 native fixture
`scripts/boo-console-check.c` passes on **Win7 and Win10**: blue cells, hidden
cursor during playback, Escape and Ctrl+C exits, restored cursor location,
size/visibility, attributes and console mode. It allocates its own console and
only terminates its own child on timeout. Logs: build/bugs-boo-console.log.
Both guest redirected boo files are also checked for absence of ESC/markers/tags.

Final gates: lint, workspace tests including approved pixel goldens, Win7 import
check, vm-smoke (46 replays each guest plus system ConPTY), vm-cli both guests,
and separate bundled ConPTY smoke pass. Standalone-min is **3,629,568 bytes**,
below 5,000,000. Logs use build/bugs-{lint,tests,size,imports,smoke,cli}*.log.
Interactive desktop/compositor timing and actual Claude/Codex sessions remain
unverified; no desktop acceptance claim is added by these headless measurements.

## Ghostty default colors follow-up (uncommitted review)

ADR 0009 records the seven implemented color keys, pinned source, full palette,
syntax and precedence. Config tests exercise names, hex forms, palette index
bases, includes, duplicate indices, invalid values and resets. VT tests query
OSC 10/11/4/12 before overrides and after resets, confirming the configured
values survive. Headless Win10 CLI checks confirm 256 default palette entries,
independent repeated palette indices, changes-only output and explain-config.

All **16 approved host PNGs remain unchanged**, with **zero changed pixels each**.
They use explicit fixture colors rather than terminal defaults; none was
regenerated. `build/golden-colors/README.txt` lists dimensions, counts and SHA256
for each. To show the visible product change separately, headless Win10 WARP
rendered identical VT bytes using the Part 1 and final executables. The sample
is **368x236**, with **81,960 changed pixels**. Re-rendering with the final
executable and the old measured colors (foreground #ffffff, background #000000,
cursor #c0c0c0, cursor text #000000) is **pixel-identical to Part 1: zero different
pixels**. This is executable evidence for color-only changes in that sample,
including unchanged geometry, glyphs and explicit palette colors. It does not
claim coverage of every possible selection, emoji or application scene.

Review `build/golden-colors/defaults-side-by-side.png`, plus the separate
`defaults-{before,after,restored}.png` files. These are offscreen renders through
the guest agent, not interactive desktop screenshots. Probe and proof scripts
are `build/colors-render.py` and `build/colors-pixel-proof.py`.

Final lint, workspace tests (including approved goldens), size, Win7 imports,
vm-smoke (46 replays per guest plus system ConPTY) and vm-cli pass. Standalone-min
is **3,645,440 bytes**, under 5,000,000. Logs:
`build/colors-p2-lint.log`, `colors-p2-tests-final.log`,
`colors-p2-size-final.log`, `colors-p2-imports.log`,
`colors-p2-smoke-final.log`, `colors-p2-cli-final.log`, `colors-p2-render.log`.
The exact Part 2 commit-path manifest is `build/golden-colors/FILES-TO-COMMIT.txt`;
installer work is excluded. Part 2 code and tests intentionally remain uncommitted.

### Boo viewport and screen ownership follow-up

The player now polls `GetConsoleScreenBufferInfo.srWindow` every frame. The
100×41 frame origin is `Left + (width-100)/2, Top + (height-41)/2`; VT CUP uses
viewport-relative coordinates, and legacy rectangular writes use buffer-relative
coordinates. Each viewport change clears the playback screen before repainting.
An initially undersized window still fails without changing the shell. During
playback a smaller viewport suspends drawing (VT displays `Resize to 100x41`;
legacy leaves the private buffer blank), and growing resumes centered playback.
Explicit per-row positioning avoids bottom-margin scrolling.

VT playback owns DECSET 1049 until the scoped guard leaves it, including write
errors and cooperative Esc/Ctrl+C/Break exits. Win7 creates and activates a
separate console text buffer; the guard reactivates the original buffer and
closes the private one. Original cursor position, size, visibility, attributes
and mode are restored. Redirected output remains one finite plain-text cycle.

Reproduce console and transport validation with `nix develop -c bash
scripts/check-boo-screen.sh` after building the Windows release binary. The
session-0 C fixture checks blue cells, blank centered margins, resize down and
back, all three exit keys, and exact equality of all 6,000 saved cells and
attributes on Win7 and Win10. It allocates only its own console. Win10 ConPTY
captures replay through Voyager7's actual VT core at 120×49 and 110×45. The
Python checker compares the complete centered rectangle against the shipped
art frames at offsets **(10,4)** and **(5,2)** and checks blank surrounding cells.
Bundled ConPTY forwards 1049; inbox ConPTY instead emits primary-screen repaint
commands. Both paths are checked for equal before/after cells and scrollback.
The fixture delays playback after the seed marker so inbox ConPTY has time to
emit the initial primary screen before switching buffers.

`full_screen_animation_restores_all_primary_cells_and_cursor_after_resize`
checks the complete VT dump after alternate-screen resize through 120×49,
110×45, 90×30 and back. It passes without a terminal-side 1049 implementation
change. Approved pixel goldens remain unchanged. Captures and validation logs
use `build/boo-screen-*`.

### Package acceptance without the owner's desktop

Default `cargo xtask vm-package` uses the guest agent's SYSTEM/session-0 process,
an acceptance installer with a distinct registration identity, and scratch
folders. It never registers an InteractiveToken task or reads screen pixels.
The probe verifies the SYSTEM token SID rather than inherited `%USERNAME%`.
Welcome, progress and completion dialog renders use the existing acceptance-only
`WM_PRINT` capture before `ShowWindow`, including child controls, and are pulled
to `build/vm-package/{win7,win10}-{welcome,progress,done}.bmp`. Installation tests
cover both scopes, cross-scope refusal, upgrades, retained choices, fonts,
OS-dependent ConPTY files, shortcuts, PATH and uninstall cleanup; the final audit
checks restoration of the original registry environment and scratch cleanup.

`cargo xtask vm-package --desktop` explicitly opts into the old Sal scheduled
task and CopyFromScreen capture. `vm-shells` also retains its explicit desktop
interoperability suite. These desktop-only checks exercise visible controls,
interactive uninstall Finish, GUI process behavior and shell integrations.
Neither command was run for this follow-up. Default acceptance does not certify
interactive compositor appearance or desktop focus behavior.

The scratch package script logs each command and retries only transient sharing
violation (32) from a silent setup operation, up to five times with 500 ms gaps;
all other errors fail immediately. This addresses image locks seen during
back-to-back scratch upgrades, without changing shipping installer behavior.

Final results: all four bundled/system × viewport captures pass exact art
placement, blank-margin and primary-screen equality checks; both native console
fixtures pass resize and Esc/Ctrl+C/Break restoration. The inbox snapshot boundary
is its initial cursor-hide update, before its alternate-buffer clear; the first
2026 bracket can arrive after that clear and is too late for a baseline.
Lint, workspace tests, size, Win7 imports, vm-smoke (46 replays each), vm-cli and
default vm-package both guests pass. Standalone-min is **3,652,608 bytes**;
setup is **13,793,047 bytes**. Final package and file-only Desktop delivery logs
are `build/boo-screen-package.log` and `build/boo-screen-delivery.log`.
OS-dependent Start Menu migration and exact final artifact hash are documented in
`packaging-acceptance-2026-11-07.md` and ADR 0011.
