# VT corpus harness

From the repository root, initialize the pinned submodule and build all three
static executables (first builds can take several minutes):

```sh
git submodule update --init --reference /home/sal/dev/Voyager7/vendor/ghostty vendor/ghostty
nix develop -c bash tests/harness/build.sh
nix develop -c bash tests/run-corpus.sh
```

Outputs are `build/harness/native/bin/vt_harness` and
`build/harness/{x86_64,x86}-windows.win7-gnu/bin/vt_harness.exe`.
The dependency is the vendored path, following Ghostty's c-vt-static example;
it does not change the submodule pin or apply repository library patches.
The compiler comes from the existing dev shell, including its Zig patches.
Win7 compatibility still depends on the separate library compatibility work;
cross-compilation alone does not prove the executable loads on Win7.

Build just one target, or optionally a DLL variant:

```sh
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast --prefix "$PWD/../../build/harness/native"'
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast -Dtarget=x86_64-windows.win7-gnu --prefix "$PWD/../../build/harness/x86_64-windows.win7-gnu"'
nix develop -c bash -c 'cd tests/harness && zig build -Doptimize=ReleaseFast -Dtarget=x86_64-windows.win7-gnu -Ddll=true --prefix "$PWD/../../build/harness/dll-x64"'
```

The DLL variant installs the library alongside the executable; the default
static executable needs no Ghostty DLL. The generated Windows PE still imports
KERNEL32, ntdll, and `api-ms-win-crt-*` DLLs: the VM needs the Universal CRT
runtime. Static here refers to libghostty-vt, not a bundled Windows CRT.
Use separate prefixes for these builds.

Run a file with `vt_harness file.vt [--cols N --rows N]`. Defaults are 40 columns
and 12 rows. Each invocation compares one-shot input against chunks of 1–31
bytes, using xorshift32 seed `0x76543210`, and prints only after the dumps match.
Any API result error, mismatch, or I/O failure exits nonzero. VT writes themselves
have no status result: upstream deliberately absorbs malformed input.

## Dump format

`VT-HARNESS 1` identifies the format. Coordinates and inclusive style-run ranges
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

The comparison covers the observable active screen and metadata in this dump.
It does not compare scrollback, inactive screens, saved cursors, parser
continuations, palette mutation, hyperlinks, or terminal responses. Truncated
input is fed as-is, with no artificial terminator appended.

## Corpus and goldens

The 27 files cover plain/wrapped text; CR/LF/BS/TAB; cursor moves; line/display
erasure; scroll margins and scrolling; 16/256/RGB colors; SGR flags; active and
restored alternate screens; disabled autowrap; line/character edits; OSC 0/2;
UTF-8, CJK, emoji and combining marks; invalid UTF-8; malformed/truncated CSI
and OSC; modes; empty input; erased backgrounds; and a 323,088-byte stress stream.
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

Actual Win7 execution is deferred until the library's Win8+ imports are fixed.
