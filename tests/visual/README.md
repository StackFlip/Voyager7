# Manual terminal visual tests

Everything runs through `demo`: choose the runner for your current shell.
Run inside Voyager7 and a comparison terminal with the same font, font size,
window dimensions and colour theme. Start at **80 columns and 24 rows**;
`screen` needs at least 60 x 12. Scroll back to inspect longer demos.
These are manual fixtures, not automatic pixel pass/fail tests.

From the repository root:

```bat
rem cmd.exe (Windows 7 and newer)
tests\visual\demo.bat
tests\visual\demo.bat unicode
tests\visual\demo.bat all --no-pause
```

```powershell
# Windows PowerShell 2.0 through PowerShell 7
.\tests\visual\demo.ps1
.\tests\visual\demo.ps1 unicode
.\tests\visual\demo.ps1 all --no-pause
```

```bash
# Bash / Git Bash; use a UTF-8 locale
bash tests/visual/demo.sh
bash tests/visual/demo.sh unicode
bash tests/visual/demo.sh all --no-pause
```

From `tests/visual/`, use `demo unicode` in cmd, `./demo.ps1 unicode` in
PowerShell, or `bash demo.sh unicode` in Bash. No executable bit is required.
No arguments lists every demo with a one-line description. A name plays just
that demo. `all` plays the first eight demos below, in catalog order, pausing
between demos. `--no-pause` skips those pauses; it does not skip the inspection
pauses inside interactive demos. PowerShell also accepts `-NoPause`.
Unknown names or extra arguments fail with a nonzero exit status.

## Demos and expected output

| Name | Correct output / what to inspect |
| --- | --- |
| `unicode` | All 13 sections of `unicode.ans`: original borders and emoji; Arabic/Persian/Urdu/Hebrew joining, lam-alef, harakat and mixed BiDi; world scripts and CJK/Hangul; Latin ranges; combining/zero-width/emoji clusters; box drawing; blocks/shapes; legacy computing/sextants; braille; Powerline/Nerd icons; SGR styles; ligatures/OSC 8; wide-character edge wrap. Joined letters and marks stay together, grid boundaries align, styles and hyperlink reset. At width 80, the wide glyph after 79 ASCII cells wraps intact; after 78 it fits exactly. Each section has a 70-cell ruler. |
| `colors-16` | All 16 foregrounds crossed with all 16 backgrounds; bright versus bold, default 39/49, inverse and reset combinations. Matching fg/bg cells deliberately hide labels. Inverse swaps colours; clearing it restores the specified pair. System colours follow your theme. |
| `colors-256` | Labelled system 0-15, cube 16-231, grayscale 232-255. Cube columns vary blue, rows vary green, planes vary red. No missing or duplicate indices; grayscale brightness rises. |
| `truecolor` | Gray/R/G/B and HSV ramps, smooth within 8-bit channel precision, red at both rainbow ends. Bash and PowerShell use the current width; resize and rerun. Cmd uses the static 72-cell, three-row-per-ramp fixture. Strong steps suggest quantization. |
| `dec-graphics` | Connected DEC special-graphics box and junctions, followed by literal ASCII after switching back. |
| `dec-line-size` | Optional double-width row, matching top/bottom halves of a tall row, then ordinary text. Unsupported terminals may show plain duplicated lines. |
| `wrap-reflow` | Eight long paragraphs mixing wide glyphs, emoji, combining marks and Arabic. Resize 80 to 40 to 100 columns, including in scrollback: every START/END pair survives, clusters remain intact, neighbours are not overwritten. |
| `throughput` | 512 numbered coloured rows, matching END IDs and DONE. No missing rows, stale colours or partial updates; scrollback limits may discard the beginning. This is a smoke test, not a timed benchmark. |
| `cursor` | Bash/PowerShell pause at DECSCUSR 1-6: blinking/steady block, underline, bar. Blink may be disabled in preferences. Cmd displays static instructions. Excluded from `all`. |
| `screen` | Bash/PowerShell write a main-screen sentinel, enter the alternate screen and scroll rows 3-9 while rows 2 and 10 stay fixed. Enter restores the sentinel and original screen. Cmd displays static instructions. Excluded from `all`. |
| `sync` | Optional Bash/PowerShell timed comparison of six split updates without/with `?2026`: supported synchronized phase shows only COMPLETE frames. Unsupported terminals may flicker in both phases. Cmd displays static instructions. Excluded from `all`. |
| `palette` | Bash queries OSC 4/10/11, consumes replies and prints hex. Silence after two seconds means unsupported, blocked or unavailable input replies. Cmd/PowerShell show static theme index 1 and default fg/bg samples, with no queries or mutation. Excluded from `all`. |
| `kitty-graphics` | Kitty graphics protocol images (ADR 0016): a gradient above its text (z=0, right half see-through); one under `TEXT-ON-TOP` (z=-1); a checker under the coloured cells but over the default ones (below backgrounds); the right half of a checker offset in its cell; the same checker stretched to 10x2 cells; zlib RGB and PNG gradients; nothing for the deleted image; and an 8x2-cell image drawn by Unicode placeholder cells. Inbox conhost (`v7-conpty = system`) prints the base64 text instead: it has no APC parser. Generated by `tests/kitty/make-fixtures.py`. |
| `kitty-animation` | A kitty animation: one square cycling red, green, blue every 400 ms until the window closes. Generated by `tests/kitty/make-fixtures.py`. |

The catalog is `demos.txt` (ASCII, LF); `generate.py` fails if its names and order
differ from the table above. All three runners use it for listing,
selection, order and interactive classification. Static demos use `.ans`, except
`wrap-reflow.txt`. The generated `cursor.ans`, `screen.ans` and `sync.ans` explain
how to run their interactive equivalents; `palette.ans` provides theme samples.
They are deliberate fallbacks where that shell has no script.

Latin coverage includes every printable Latin-1 code point, Latin Extended A-G
and Latin Extended Additional, including unassigned slots. C0/C1 controls are
excluded; NBSP and soft hyphen may be blank. Box drawing U+2500-257F, blocks
U+2580-259F, geometric shapes U+25A0-25FF, braille U+2800-28FF and legacy computing
U+1FB00-1FBFF appear in code-point order, with hex row labels. Unassigned slots
and unsupported glyphs may show tofu. Powerline U+E0A0-E0D4 and Nerd icons need a
matching Nerd Font; unused PUA slots vary by font version. Ligatures need font
and terminal support. Emoji presentation and cluster width vary by font and
Unicode version. Inspect Arabic joining and mark attachment separately from
BiDi ordering: an LTR-only terminal is not an ordering oracle.

## Bytes, encoding and cleanup

Static fixtures are generated UTF-8 without BOM, with CRLF and literal escape
bytes. They can also be displayed directly with `type` or `cat`.
Cmd saves the active code page, runs `chcp 65001`, uses `type`, resets SGR and
restores the code page on normal completion, including unknown-name failures.
Its batch source is ASCII-only, CRLF, with simple commands for Windows 7's
code-page-65001 parser. Cancelling an entire batch at cmd's Ctrl-C prompt can
bypass cleanup; rerun `chcp` with your previous code page if needed.

PowerShell saves/restores both `[Console]::OutputEncoding` and `$OutputEncoding`
in `try/finally`, selects UTF-8, and resets SGR even on errors. Static bytes use
`[System.IO.File]::ReadAllBytes` and `[Console]::OpenStandardOutput().Write`,
without text decoding or re-encoding. Microsoft documents both [ReadAllBytes](https://learn.microsoft.com/en-us/dotnet/api/system.io.file.readallbytes)
and [OpenStandardOutput](https://learn.microsoft.com/en-us/dotnet/api/system.console.openstandardoutput)
as available in .NET 2.0, used by Windows PowerShell 2.0. Sources use `[char]27`, not backtick-e, and ASCII
with CRLF. Run in a console host; PowerShell ISE is not a VT console.
Bash uses `cat` and resets SGR through an EXIT trap, including INT/TERM.
Cleanup returns SGR to defaults; it cannot snapshot arbitrary pre-existing SGR.

For byte capture use shell-native byte redirection in Bash or cmd:

```bash
bash tests/visual/demo.sh unicode > unicode.vt
```

```bat
tests\visual\demo.bat unicode > unicode.vt
powershell.exe -NoProfile -File tests\visual\demo.ps1 unicode > unicode-ps.vt
```

Run those Windows capture commands **inside cmd**. Older PowerShell pipelines,
`Out-File` and redirection may transcode native bytes. For PowerShell 7 use
`pwsh` instead of `powershell.exe`. If local script policy blocks execution,
per-process `-ExecutionPolicy Bypass` before `-File` works where policy permits.

## Interactive scripts and optional features

The runners use `truecolor.sh`/`.ps1`, `terminal-modes.sh`/`.ps1` and `palette.sh`.
Do not pipe interactive demos. Bash needs awk for ramps, optionally tput for
width, and stty/od for palette replies. Static and cmd demos have no dependencies.
For explicit width or the optional palette setter, invoke the supporting script:

```bash
bash tests/visual/truecolor.sh 100
bash tests/visual/palette.sh --set
```

```powershell
.\tests\visual\truecolor.ps1 -Width 100
```

The palette setter changes index 1 and defaults, then resets **profile defaults**
via OSC 104/110/111, not previous runtime overrides. Use a disposable tab.
Queries alone do not change colours. Replies need a raw VT input path; legacy
Win7 input may not deliver them even if colour setting works.

Mode scripts clean up on normal exit and ordinary interruption: SGR reset,
full-screen margins, visible default cursor, synchronization off, main screen.
They restore conventional defaults, so start from a normal shell prompt.
If an interrupted display leaves modes behind, from Bash run:

```bash
printf '\033[?2026l\033[r\033[0m\033[0 q\033[?25h\033[?1049l\033(B'
```

In PowerShell:

```powershell
$e = [string][char]27
[Console]::Write($e+'[?2026l'+$e+'[r'+$e+'[0m'+$e+'[0 q'+$e+'[?25h'+$e+'[?1049l'+$e+'(B')
```

Extended underline `4:x`, underline colour `58`, overline, blink, OSC 8, DEC line
size, palette operations and synchronized output have varying support. Ignoring
an optional feature alone is not a regression. Stock Windows 7 conhost cannot
render the full suite. No fixture uses clipboard access, external image downloads
or Ghostty-only protocols.

## Maintenance and verification

`python3 tests/visual/generate.py` recreates every `.ans` and `wrap-reflow.txt`
using the standard library (Python 3.9+). Runners, catalog, supporting scripts and
README are maintained separately. `.gitattributes` protects binary fixture bytes,
CRLF batch/PowerShell sources and LF Bash/Python/Markdown/catalog sources.

Linux verification for this change: all Bash sources pass `bash -n`; runner
listing, every name, and `all --no-pause` run through a PTY, with scripted input
for interactive modes. Static output is compared byte-for-byte with its fixture
plus the runner's final reset. Generation is byte-identical on repeat. UTF-8,
BOM, ASCII source and line endings are checked. Both prior Unicode shell branches
are compared with the new fixture: all 296 content lines in 13 sections,
including every escape sequence; only the old clear-screen/pause wrapper is removed and explicit SGR resets added.
PowerShell 7.6.9 from `nix shell nixpkgs#powershell` also passed the PTY
listing, every demo, both `all` modes, unknown-name failure, raw-byte fixture
checks and encoding restoration on success and failure. Its Linux host
may prepend terminal initialization sequences before the runner starts.
These checks prove stream behavior, not glyph rendering. Windows cmd/PS 2.0
execution and visual resize inspection require separate manual validation;
no VM or Cargo gates are needed to use this suite.

Protocol references:
[Microsoft console VT](https://learn.microsoft.com/en-us/windows/console/console-virtual-terminal-sequences),
[xterm sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html),
[Unicode charts](https://www.unicode.org/charts/).
