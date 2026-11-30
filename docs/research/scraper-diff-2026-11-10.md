# Portable Scraper diff — 2026-11-10

`crates/v7-backend-scraper` is our own `no_std` + `alloc` implementation. There
are no runtime dependencies, app links, Windows calls, hook changes or VM runs.
The workspace glob registers it; `v7-vt` is a test-only dependency.

The model stores full buffer CHAR_INFO cells (UTF-16 unit + WORD attributes), an
inclusive viewport, buffer dimensions, cursor visibility/shape/blink and the 16 RGB
palette entries. It retains leading/trailing flags. Coordinates and hints are
validated before conversion. Caps: 512 columns, 4096 rows, 1,048,576 buffer cells,
4096 scroll rows per call, caller-selected output budget up to 128 MiB. Snapshots
allocate at initialization/reconfiguration; mutate their storage in place. Diff
allocates output and two 4096-entry hash arrays at initialization only. Overflow
returns an error without exposing a partial stream; reconfigure and retry.

Palette: OSC 4 preserves exact RGB values, including changes affecting existing
indexed cells and history. Windows BGR indices are permuted to ANSI RGB indices.
SGR uses explicit palette colours, reverse and underline, changing only parameters
that differ. Row comparison skips equal rows; changed cells use contiguous runs,
with a bounded ASCII row copy for full uniform runs. Wide leads emit once, tails
are skipped, adjacent UTF-16 surrogate units combine into a scalar. Changes to a
pair repaint its lead. NUL/control cells normalize to spaces; isolated surrogates
to U+FFFD. The Unicode contract is canonical console width pairs (CJK and wide
supplementary glyphs); arbitrary combining-unit grids or font-specific widths are
not reconstructed. LVB grid-line decoration bits remain in the model but have no
implemented VT equivalent. These are integration limits, not claimed oracle coverage.

Scroll: negative dy means up, matching WinEvents. LF at the bottom of the full
primary screen sends departing rows to scrollback; downward scroll uses CSI T.
An exact count preserves the old departing rows. Supply `scrolled_out` when those
rows were modified between observations; it overrides their contents before LF.
Counts exceeding the viewport height **require** all departing rows, since neither
snapshot contains the lost intermediate output. Missing rows return MissingHistory.
Unknown dy searches hashed rows in both directions, confirms matches cell by cell,
and requires at least two surviving rows. Repeated rows and total replacement are
inherently ambiguous; unchanged first rows suppress inference. Known zero disables
inference. Dirty ranges are advisory and never exclude reconciliation: the spike
found silent writes and Esc clearing. A future reader can use them to reduce reads.

The receiver owns resizing: resize libghostty-vt to the new viewport dimensions
before feeding the stream (the oracle disables pulling history on growth). Size
changes force a full repaint. A nonzero dy crossing a resize epoch is rejected;
drain scrolling before reconfiguration. Buffer-only resizes and viewport movement
are handled by projecting the new viewport. The caller owns history effects of
its terminal resize operation. Conversion assumes exclusive ownership of a primary
screen with full scroll margins and origin mode off. It temporarily disables wrap,
restores wrap, resets SGR and places/styles the cursor. It does not claim a globally
shortest VT encoding; it minimizes repaint spans, repeated SGR and adjacent moves.

Oracle tests use libghostty-vt through v7-vt, comparing every visible cell's text,
RGB colours, reverse/underline and cursor state. Cases: cls; Esc input-line clear;
full TUI redraw; known/inferred dir-style scrolling by 1/8/25; exact departing cell
and style records in history; multi-screen and supplied-history scrolling; CJK,
emoji surrogate pairs and replacing wide cells; viewport changes, downward scroll,
caps/errors; 300 fixed-seed frames with 30,000 random cell mutations and repeated
resizes (seed `0x710ABCDE12345678`). A separate allocator-counting process measures
zero allocations across 1000 240×80 conversions, alternating known/unknown scroll.
It measures our conversion only, not Ghostty's ingestion or a Windows reader.

Re-run benchmarks:

```
nix develop -c cargo run --release -p v7-backend-scraper --example diff_bench
```

Linux x86_64, Intel i7-9750H, Rust 1.96.0, release LTO. Each case has 20 warmups,
2001 individually timed frames; p95 is sorted index floor(0.95*n). Fixtures are
uniform-colour printable ASCII; scroll counts are known. Output buffers and timing
vectors are allocated before sampling. The baseline repaints every changed row,
with identical wrap/cursor framing, but does **not** preserve scrollback; its timing
is a lower bound for equivalent semantics. Host scheduling/frequency are uncontrolled;
these are diff microbenchmarks, not Windows read or end-to-end latency measurements.
| Size | Case | median ns | p95 ns | n | VT bytes | Row baseline bytes | baseline median ns | baseline p95 ns |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 80×25 | one line | 2428 | 2937 | 2001 | 129 | 131 | 1831 | 2054 |
| 80×25 | scroll 1 | 2365 | 2489 | 2001 | 138 | 2451 | 7591 | 12317 |
| 80×25 | scroll 25 | 3659 | 3904 | 2001 | 2241 | 2451 | 7363 | 7827 |
| 80×25 | redraw | 7009 | 14049 | 2001 | 2209 | 2451 | 8065 | 17611 |
| 120×40 | one line | 5260 | 7535 | 2001 | 169 | 171 | 4034 | 5223 |
| 120×40 | scroll 1 | 5241 | 9912 | 2001 | 178 | 5506 | 17014 | 35135 |
| 120×40 | scroll 25 | 6232 | 14810 | 2001 | 3250 | 5506 | 14857 | 38244 |
| 120×40 | redraw | 13452 | 17811 | 2001 | 5114 | 5506 | 14838 | 29328 |
| 240×80 | one line | 16283 | 20640 | 2001 | 289 | 291 | 12453 | 17609 |
| 240×80 | scroll 1 | 17281 | 31094 | 2001 | 298 | 20586 | 56854 | 88025 |
| 240×80 | scroll 25 | 20133 | 36835 | 2001 | 6250 | 20586 | 57052 | 109591 |
| 240×80 | redraw | 47763 | 71705 | 2001 | 19794 | 20586 | 51464 | 77923 |

Single-row scrolling emits 94.4%, 96.8% and 98.6% fewer bytes than the row baseline
at the three sizes. One-line repaint is slightly slower than the simpler baseline;
the savings come chiefly from scrolling and shared style state. Full redraw still
scans/emits every cell. No Windows reader was added: chunking/synchronization needs
the separately running hook spike's results and seam 3 before app integration.

Definitions: [Microsoft CHAR_INFO](https://learn.microsoft.com/en-us/windows/console/char-info-str),
[Microsoft CONSOLE_SCREEN_BUFFER_INFOEX](https://learn.microsoft.com/en-us/windows/console/console-screen-buffer-infoex),
[ECMA-48](https://ecma-international.org/publications-and-standards/standards/ecma-48/),
[xterm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html).
No winpty or ConEmu implementation was copied.

Gates: `nix develop -c cargo xtask lint` passed; `nix develop -c cargo test
--workspace -- --test-threads=1` passed (300 tests); `nix develop -c cargo xtask
package` passed, including the Win7 import check. Standalone-min remains 4,256,256
bytes (zero growth). No commits were made.
