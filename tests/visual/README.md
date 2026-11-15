# Manual terminal visual tests

Run these inside Voyager7 and another terminal with the same font, font size,
window dimensions and colour theme. Start at **80 columns and 24 rows** (the screen
mode needs at least 60 x 12). Scroll back to inspect the longer files. These are
original manual fixtures, not automatic pass/fail tests. No dependencies are
needed for static files or the cmd demo. The scripts use Bash/Git Bash or Windows
PowerShell **2.0, 5.1 or 7**; the generator alone needs Python 3.9+.

## Files and expected results

| File | Tests / what correct looks like |
| --- | --- |
| `unicode-demo.bat` | cmd/Bash polyglot: retains every original sample, adds Arabic joining/lam-alef/harakat, Persian/Urdu/Hebrew, mixed BiDi, CJK, Hangul, Indic/Thai/Tamil, Latin, emoji clusters, styles, ligatures, Powerline, OSC 8 and edge wrapping. Each section has a 70-cell ruler. Joined letters and marks stay together; grid boundaries line up; resets prevent style leakage. |
| `colors-16.ans` | All 16 foregrounds crossed with all 16 backgrounds; explicit bright vs bold, default 39/49 and reverse-video/reset combinations. Matching fg/bg cells deliberately hide their labels. Inverse swaps fg/bg, and clearing it restores the specified pair. System colours follow your theme. |
| `colors-256.ans` | Labelled system 0-15, cube 16-231 and grayscale 232-255. Cube rows vary blue, rows within each red plane vary green; ramp brightness rises. No missing/duplicated indices. |
| `truecolor.ans` | Static 72-cell 24-bit gray/R/G/B and HSV ramps. Changes should be smooth, with red at both ends of the rainbow. Strong steps suggest quantization; slight steps are inherent in 8-bit channels or display output. |
| `truecolor.sh` | Same five ramps generated to current terminal width, or an explicit width. Resize and rerun; rows should fill the chosen width. Requires awk and optionally tput. |
| `truecolor.ps1` | PowerShell version, using the host window width or `-Width`; same expected result. |
| `dec-graphics.ans` | DEC special graphics designation: connected box and junctions from ASCII characters, followed by literal ASCII after switching back. |
| `dec-line-size.ans` | **Optional** DECDWL/DECDHL: double-width row, two matching halves of a tall row, then ordinary text. Unsupported terminals may show plain duplicated lines. |
| `wrap-reflow.txt` | Eight long paragraphs mixing wide glyphs, emoji clusters, combining marks and Arabic. Resize 80 → 40 → 100 columns, including while viewing scrollback: every START/END pair survives, clusters remain intact, neighbours are not overwritten. |
| `throughput.ans` | 512 numbered, coloured rows with matching END IDs and DONE. Look for missing rows, stale colours and partial updates; scrollback limits may discard the beginning. This is a smoke test, not a timed benchmark. |
| `terminal-modes.sh` | Interactive `cursor`, `screen` and optional `sync` modes; details below. |
| `terminal-modes.ps1` | PowerShell equivalents of those three modes. |
| `palette.sh` | **Optional** OSC 4/10/11 query; consumes replies and prints hex. `--set` also changes palette index 1 and defaults, then resets to profile defaults. Requires stty and od. |
| `generate.py` | Recreates the polyglot and all static fixtures with Python's standard library. Script/demo prose is authored here; interactive scripts and this README are maintained separately. |

The Latin section covers every printable Latin-1 code point and Latin Extended
A-G and Latin Extended Additional (including unassigned slots). C0/C1 controls are deliberately excluded; NBSP and soft hyphen can be blank.
Box drawing U+2500-257F, blocks U+2580-259F, geometric shapes U+25A0-25FF,
braille U+2800-28FF and legacy computing U+1FB00-1FBFF are emitted in code-point
order. The legacy range includes all sextants and unassigned slots, so some tofu
can be expected. Hex row labels let you identify the glyph under inspection.

Powerline U+E0A0-E0D4 and the labelled Nerd icons require a matching **Nerd Font**;
unused PUA slots vary by font version. Combining and CJK alignment samples include
explicit cell-count expectations. Emoji presentation and cluster width vary by
Unicode version and fallback font. BiDi is not enabled in every terminal: inspect
joining/mark attachment separately from visual ordering; an LTR-only comparison
terminal is not an ordering oracle. Programming ligatures require a font and
terminal configuration that enable them.

## Run from the repository root

In **cmd.exe**, select UTF-8 before typing fixtures (the polyglot selects and
restores it itself):

```bat
chcp 65001
tests\visual\unicode-demo.bat
tests\visual\unicode-demo.bat --no-pause > unicode-demo.vt
type tests\visual\colors-16.ans
type tests\visual\colors-256.ans
type tests\visual\truecolor.ans
type tests\visual\dec-graphics.ans
type tests\visual\dec-line-size.ans
type tests\visual\wrap-reflow.txt
type tests\visual\throughput.ans
powershell.exe -NoProfile -File tests\visual\truecolor.ps1
powershell.exe -NoProfile -File tests\visual\terminal-modes.ps1 -Mode screen
```

Choose `-Mode cursor` or `-Mode sync` for the other interactive modes. Use `pwsh`
instead of `powershell.exe` to compare PowerShell 7. If local script policy blocks
execution, a per-process `-ExecutionPolicy Bypass` before `-File` works for these
local scripts where policy permits it. Git Bash users can launch the Bash scripts
from cmd with `bash tests/visual/truecolor.sh`,
`bash tests/visual/terminal-modes.sh cursor`, or `bash tests/visual/palette.sh`.

In **PowerShell** (2.0 and newer), use `cmd /c type` to preserve the static files'
raw UTF-8 and escape bytes. Repeat the last command with **any `.ans` or `.txt`
filename in the table**:

```powershell
chcp.com 65001
& .\tests\visual\unicode-demo.bat
& .\tests\visual\unicode-demo.bat --no-pause
cmd.exe /d /c type tests\visual\colors-16.ans
cmd.exe /d /c type tests\visual\colors-256.ans
cmd.exe /d /c type tests\visual\truecolor.ans
cmd.exe /d /c type tests\visual\wrap-reflow.txt
& .\tests\visual\truecolor.ps1
& .\tests\visual\truecolor.ps1 -Width 100
& .\tests\visual\terminal-modes.ps1 -Mode cursor
& .\tests\visual\terminal-modes.ps1 -Mode screen
& .\tests\visual\terminal-modes.ps1 -Mode sync
```

Avoid `Get-Content`, `Out-File`, or PowerShell redirection when comparing byte
streams: older versions can transcode them. For capture, perform redirection
inside cmd: `cmd.exe /d /c "tests\visual\unicode-demo.bat --no-pause > unicode-demo.vt"`.
For the optional palette demo, launch `bash tests/visual/palette.sh` in Git Bash.

In **Bash / Git Bash**, use a UTF-8 locale:

```bash
bash tests/visual/unicode-demo.bat
bash tests/visual/unicode-demo.bat --no-pause > unicode-demo.vt
cat tests/visual/colors-16.ans
cat tests/visual/colors-256.ans
cat tests/visual/truecolor.ans
cat tests/visual/dec-graphics.ans
cat tests/visual/dec-line-size.ans
cat tests/visual/wrap-reflow.txt
cat tests/visual/throughput.ans
bash tests/visual/truecolor.sh          # detected width
bash tests/visual/truecolor.sh 100      # explicit width
bash tests/visual/terminal-modes.sh cursor
bash tests/visual/terminal-modes.sh screen
bash tests/visual/terminal-modes.sh sync
bash tests/visual/palette.sh           # queries only
bash tests/visual/palette.sh --set     # optional mutation in a disposable tab
```

No executable bit is required. Bash scripts use portable shell constructs except
Bash's timed `read` in the palette demo and the polyglot's CRLF entry wrapper.
Do not run interactive modes through a pipe. Palette query replies require a raw
VT input path; legacy Win7 console input may not deliver them even if colour
setting works. Silence after two seconds means unsupported, blocked or unavailable
input replies. The script consumes replies to avoid sending them to the shell.

## Interactive modes and optional features

`cursor` pauses on each DECSCUSR value 1-6: blinking/steady block, underline, bar.
Blink may be disabled by terminal preferences. `screen` writes a main-screen
sentinel, enters the alternate screen, then scrolls rows 3-9 while rows 2 and 10
stay fixed. Enter leaves the alternate screen: the sentinel and original screen
must return. `sync` compares six deliberately split updates without and with
`?2026`: with support, only COMPLETE frames should appear during the synchronized
phase; without support, both phases can flicker. Pauses allow inspection.

The scripts clean up on normal exit and ordinary interruption: SGR reset,
full-screen margins, visible default cursor, synchronization off, main screen.
They restore conventional defaults rather than snapshotting all incoming modes;
run from a normal shell prompt. The palette setter uses OSC 104/110/111 to reset
**profile defaults**, not pre-existing runtime colour overrides. Use a disposable
tab for `--set`. Queries alone do not change colours.

Extended underline styles `4:x`, underline colour `58`, overline, blink, OSC 8,
DEC line size, OSC palette operations and synchronized output have varying
support across Windows console versions and modern VT terminals. They are
labelled optional; an ignored feature alone is not a rendering regression. Stock
Windows 7 conhost is not a suitable renderer for the full suite. No fixture uses
Ghostty-only protocols, clipboard access or external image downloads.

If interrupted display leaves modes behind, from Bash run:

```bash
printf '\033[?2026l\033[r\033[0m\033[0 q\033[?25h\033[?1049l\033(B'
```

In PowerShell, the equivalent is:

```powershell
$e = [string][char]27
[Console]::Write($e+'[?2026l'+$e+'[r'+$e+'[0m'+$e+'[0 q'+$e+'[?25h'+$e+'[?1049l'+$e+'(B')
```

## Maintenance and verification

Keep `unicode-demo.bat` **UTF-8 without BOM, CRLF, literal ESC byte**. Its first
line normalizes CRLF before Bash parses the heredoc containing the cmd branch.
All static `.ans`/`.txt` fixtures are UTF-8 without BOM and CRLF, allowing plain
`type`/`cat` output without relying on LF-only terminal newline handling. Bash
scripts and the generator use LF; PowerShell sources are ASCII with CRLF and use
`[char]27`, never the newer backtick-e syntax. `.gitattributes` protects these
choices. Regenerate static files using `python3 tests/visual/generate.py`.

Linux checks for this revision: Bash syntax (including the normalized polyglot),
UTF-8/BOM/line-ending checks, preservation of all previous demo output, exact
colour index coverage, deterministic regeneration, Bash gradient endpoint/width
checks, scripted mode cleanup, palette reply capture/reset and input-mode restoration
in a local pseudo-terminal, and ingestion by the existing native VT harness.
The harness compares one-shot ingestion with chunks of 1-31 bytes at 80 x 24.
These establish byte and parser behaviour, not pixel rendering. Windows cmd and
PowerShell execution, real glyph rendering, resize behaviour and palette replies
still require manual inspection. No VM or Cargo gates are needed to use this suite.

To repeat the shell syntax checks (plain `bash -n` cannot execute the polyglot's
normalizing wrapper):

```bash
for file in tests/visual/*.sh; do bash -n "$file" || break; done
python3 -c 'from pathlib import Path; import sys; sys.stdout.buffer.write(Path("tests/visual/unicode-demo.bat").read_bytes().replace(b"\r\n", b"\n"))' | bash -n
```

Protocol references used for sequence meanings (all fixture content is original):
[Microsoft console VT reference](https://learn.microsoft.com/en-us/windows/console/console-virtual-terminal-sequences),
[xterm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html),
and [Unicode character charts](https://www.unicode.org/charts/).
