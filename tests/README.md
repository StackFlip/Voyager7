# Terminal tests

## Visual rendering demo

[`rendering-demo.bat`](rendering-demo.bat) is a single cmd.exe/Bash polyglot,
ported from COSMIC Terminal's rendering demo. It displays light/heavy/double
borders, Powerline arrows against colored backgrounds, emoji rows, explicit
text/emoji selectors, and bold emoji.

From the repository root, run it in the terminal being tested:

```bat
tests\rendering-demo.bat
```

The same file runs on Linux with Bash:

```sh
bash tests/rendering-demo.bat
```

It waits for Enter. Pass `--no-pause` to capture its ANSI/UTF-8 stream instead:

```bat
tests\rendering-demo.bat --no-pause > rendering-demo.vt
```

On Windows it temporarily selects UTF-8 code page 65001 and restores the previous
code page on normal completion. Keep the source **UTF-8 without BOM, with CRLF line
endings**; `.gitattributes` preserves CRLF for Windows 7 cmd. The first line lets
Bash normalize CRLF before parsing its section. The `RENDERING_ESC` assignment
contains a literal escape byte. The sections deliberately
duplicate the cases so Windows needs no Bash, Python, or PowerShell installation.

Both paths were checked against Windows 7 cmd.exe and Bash: their captured output
matches after CRLF/LF normalization. A separate real-console check verified that
direct invocation waits for Enter and returns to the same cmd session. UTF-8/LF
files passed redirected-output tests but were misparsed in a native Win7 console,
which could close the session; the CRLF requirement prevents that. These checks
validate the script's behavior, not the terminal's rendering. Displaying ANSI
colors and color emoji still requires a
capable terminal and suitable fonts; stock Windows 7 conhost is not that renderer.
See the [rendering acceptance checks](../docs/terminal-rendering.md#renderer-acceptance-checks).

## VT corpus harness

From the repository root, initialize the pinned submodule and build both
static executables (first builds can take several minutes):

```sh
git submodule update --init --reference /home/sal/dev/Voyager7/vendor/ghostty vendor/ghostty
nix develop -c bash tests/harness/build.sh
nix develop -c bash tests/run-corpus.sh
```

Outputs are `build/harness/native/bin/vt_harness` and
`build/harness/x86_64-windows.win7-gnu/bin/vt_harness.exe` (Voyager7 is x64-only).
The build script copies the pinned vendored source to `build/ghostty-src` and
applies the repository library patches there. It leaves the submodule untouched.
The compiler comes from the existing dev shell, including its Zig patches.
Win7 compatibility still depends on the separate library compatibility work;
cross-compilation alone does not prove the executable loads on Win7.

Build just one target, or optionally a DLL variant (after preparing the source):

```sh
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast --prefix "$PWD/../../build/harness/native"'
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast -Dtarget=x86_64-windows.win7-gnu --prefix "$PWD/../../build/harness/x86_64-windows.win7-gnu"'
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast -Dtarget=x86_64-windows.win7-gnu -Ddll=true --prefix "$PWD/../../build/harness/dll-x64"'
```

The DLL variant installs the library alongside the executable; the default
static executable needs no Ghostty DLL. The Windows harness imports the in-box `msvcrt.dll` for test file I/O and uses
its own startup stub. The build generates an import library with `llvm-dlltool`
(from the dev shell) using the explicit test-only exports in `msvcrt.def`. Check it with `scripts/check-win7-imports.py --allow-msvcrt`.
The standalone libghostty-vt archive and its smoke executable need no CRT.
Use separate prefixes for these builds.

Run a file with `vt_harness file.vt [--cols N --rows N]`. Defaults are 40 columns
and 12 rows. Each invocation compares one-shot input against chunks of 1–31
bytes, using xorshift32 seed `0x76543210`, and prints only after the dumps match.
Any API result error, mismatch, or I/O failure exits nonzero. VT writes themselves
have no status result: upstream deliberately absorbs malformed input.

## Dump format

`VT-HARNESS 2` identifies the format. Coordinates and inclusive style-run ranges
are zero-based. Each `row` includes its soft-wrap flag, then one `[text]:width`
token per cell, including empty cells and trailing spaces. Width values are
0=narrow, 1=wide, 2=wide tail, 3=wide wrap head. Full grapheme clusters are
preserved. Non-ASCII codepoints and reserved characters use `\u{HEX}` escapes;
titles escape individual UTF-8 bytes with the same notation. Output is ASCII
with LF endings on both platforms. No paths, timestamps, pointers or internal
style IDs enter the dump. Styles include all public SGR fields, with default,
palette-index and RGB colors distinguished. Background-only erased cells are
resolved explicitly, because the grid style lookup only resolves the style ID.
Every mode named in the pinned public `modes.h` is queried, including disabled
modes. Title, cursor style, pending wrap and active screen are included.

After the active rows, `scrollback rows=N` introduces all retained history,
oldest first. History uses the same `row` and `style` records, with numbering
restarting at zero. `SCROLLBACK_ROWS` supplies the count and HISTORY-tagged
`ghostty_terminal_grid_ref` resolves each cell, including graphemes and styles.
The complete dump participates in the chunked versus one-shot comparison.

The final records explicitly report API gaps:

```text
inactive-screen unavailable public-api
saved-cursor unavailable public-api
```

At the pinned revision, `terminal_get` has no inactive-screen selector or saved
cursor getter. The public `screen.h` exposes cell and row values, not a screen
handle or page iterator. The `c-vt-grid-traverse` example resolves active cells;
SCREEN and HISTORY point tags extend that lookup to the current screen's history,
not to the other screen. Tracked references can snapshot previously anchored
individual cells while their owning screen is inactive, but cannot enumerate an
arbitrary inactive screen or its pages. Snapshot encode/decode can preserve both
screens and saved cursors, but exposes no structured getters for these fields;
this harness does not interpret private snapshot payloads or internal pointers.
Consequently an alt-active fixture does **not** compare the hidden primary,
and saved-only fixtures do **not** compare the saved cursor slot. Restore/return
fixtures compare their observable effects (position, SGR, origin mode and text).
Full inactive-screen and saved-slot comparison remains an upstream API gap.

Parser continuations, palette mutation, hyperlinks, and terminal responses also
remain outside this dump. Truncated input is fed as-is, with no artificial
terminator appended.

Optional `<file>.vt.options` files describe host operations, using one decimal
`key value` pair per line. `scrollback-max-lines` and `scrollback-max-bytes` set
public terminal options before either feed; `resize-cols` and `resize-rows`
(both required together) call `ghostty_terminal_resize` after each complete feed.
Limits are page-granular estimates, not exact retained-line counts. A zero byte
limit disables history. Resize reflows the primary when autowrap is enabled.
The dimensions and resulting rows in the dump are those after resizing. This
uses the host API because CSI 8 t only requests a resize via a callback.
Copy sidecars alongside the VT files, including when running on Windows.

## Corpus and goldens

The original 27 files cover plain/wrapped text; CR/LF/BS/TAB; cursor moves; line/display
erasure; scroll margins and scrolling; 16/256/RGB colors; SGR flags; active and
restored alternate screens; disabled autowrap; line/character edits; OSC 0/2;
UTF-8, CJK, emoji and combining marks; invalid UTF-8; malformed/truncated CSI
and OSC; modes; empty input; erased backgrounds; and a 323,088-byte stress stream.
Cases 28–40 add styled history, history plus a partial DECSTBM region (region
scrolls must not append history), page-granular line pruning, disabled history,
primary content left behind an active alternate, DECSC/DECRC with SGR and origin
mode, 1048 saved/restored, 1049 restored, ED 3, resize/reflow of wrapped history,
and an alternate retained through mode 47. The saved-only and inactive cases
record the API limits above; they are inputs for future getter coverage.
The filenames describe each case. `gen_small.py` and `gen_stress.py` regenerate
exact fixture bytes using only Python's standard library:

```sh
nix develop -c python3 tests/corpus/gen_small.py
nix develop -c python3 tests/corpus/gen_stress.py
```

Goldens were captured on Linux with the pinned Ghostty revision c7f68a7 and the
native static ReleaseFast harness at the default dimensions. To intentionally
refresh them after reviewing a behavior or format change:

```sh
nix develop -c bash -c 'set -e; for f in tests/corpus/*.vt; do build/harness/native/bin/vt_harness "$f" > "tests/corpus/expected/$(basename "$f" .vt).txt"; done'
```

`tests/run-corpus.sh [harness-path]` diffs every result and reports failures.
An `.exe` path selects Wine automatically and reports whether Wine was used.
Without Wine it exits 77. Wine is optional; it is not installed by the build.
If desired, try `nix shell nixpkgs#wine64` and run:

```sh
bash tests/run-corpus.sh build/harness/x86_64-windows.win7-gnu/bin/vt_harness.exe
```

## Windows 7 VM

Copy the appropriate `vt_harness.exe`, `tests/run-corpus.bat`, and the entire
`tests/corpus` directory (preserving raw bytes) to the VM. No Python or PowerShell
is required there. In cmd.exe, from the copied tests directory:

```bat
run-corpus.bat C:\voyager-tests\vt_harness.exe C:\voyager-tests\output
```

The batch script runs every fixture, writes `<case>.txt`, and returns nonzero
if any harness invocation fails. Copy the output directory back to Linux:

```sh
diff -ru tests/corpus/expected /path/to/copied/output
```

The patched build and packaged runner have been verified on the real Win7 VM;
see `docs/test-results.md` and the scrollback results recorded with this change.

## CRT-free Windows library smoke test

Run inside the dev shell:

```sh
nix develop -c bash scripts/build-vt.sh
nix develop -c bash tests/no-crt/build.sh
python3 tests/test_check_win7_imports.py
```

The Windows outputs include `build/out/x86_64-windows.win7-gnu/lib/ghostty-vt-static.lib`
and `build/no-crt/vt-no-crt.exe`. The smoke test supplies its own entry point,
creates a terminal through the public C API, writes VT bytes, verifies the first
cell is `H`, frees the terminal and exits with a status. It links only kernel32
and ntdll, with no C runtime or CRT startup. Run the import checker before copying
it into a VM; an exit status of zero is the runtime pass condition.

Patch 0003 disables the Windows SIMD helpers by default and builds Wuffs with
its existing minimal headers and no-libc support. Ghostty's default allocator
uses Zig's page allocator backed by VirtualAlloc, avoiding the SMP
allocator's dependency on host TLS startup glue. The compiler runtime
supplies memory and math helpers. Explicit `-Dsimd=true` opts back into libc and
will fail the no-UCRT gate. Linux retains its upstream SIMD default.

The corpus harness deliberately uses msvcrt for file I/O; it is not a shipped
application. Its startup and compatibility macros belong only to the harness,
and are never added to the libghostty-vt archive.

Cases 41–46 add long titles and graphemes, capped page churn, shrinking wide
text, growing styled text, and disabled-history churn. Regenerate their inputs
with `python3 tests/corpus/gen_no_crt.py`. Their text goldens were captured with
the pinned native Linux harness; the complete corpus now contains 46 fixtures.

The Windows page allocator favors a small standalone integration over allocation
density: small allocations each reserve virtual address space at OS granularity.
An embedder can supply a `GhosttyAllocator` backed by its own capped heap.
