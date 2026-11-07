# Inbox ConPTY TUI investigation, 2026-11-07

This is an evidence ledger, not a certification that Claude Code or Codex works.
The owner VM is Windows 10 19045.6456. Win7 has no Backend. The executable uses
inbox kernel32 ConPTY, with flags zero. No newer ConPTY has been bundled.

## Reproduction and artifacts

`cargo xtask vm-tui` runs the shared replay and selection checks on both guests,
then ConPTY probes on Win10. Output artifacts are pulled to `build/tui-*.txt`.
`trace` records bytes received from ConPTY; `grid` records Ghostty's logical
screen and history. The diagnostic desktop snapshot additionally writes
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
| Synchronized output 2026 | Ghostty parses mode | Surface does not install a render-hold callback. Even successful transport would leave a Voyager7 presentation gap. |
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
