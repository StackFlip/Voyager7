# Status and open items, end of 2026-11-06

Continues [plan-2026-11-05.md](plan-2026-11-05.md). Roadmap steps 2 to 5 are done in
their first form: CRT-free libghostty-vt, workspace and toolchain, Text Engine with
font discovery, sprites, bidi (ADR 0006) and a plain-text fast path, cell geometry,
the D3D11 Renderer with color glyphs, decorations and a row cache, and the ConPTY
Backend with keyboard input. Windows 7 starts and shows "ConPTY unavailable".

## Gates that exist

`cargo xtask lint`, `check-imports`, `size` (5 MB), `vm-smoke` (46 replays, window
smoke, ConPTY smoke on Windows 10), `vm-render` (WARP images checked on both VMs,
GPU output equal to the CPU reference for the owner's bidi lines), `vm-desktop`
(responsiveness on the real desktops). Every VM call is serialized with
`flock build/vm.lock`.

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

Nothing is waiting on the owner.

## Open engineering items

1. Memory: idle private bytes are 36 MiB (Windows 7) and 42 MiB (Windows 10); the
   row cache alone is 6.7 MiB at 80x24. Needs a breakdown and a budget.
2. The Surface is capped at 64 rows; a 240x67 window is clamped. Lift the cap.
3. Keypress to frame is 47 ms on the Windows 10 VM (WARP); the alpha budget is one
   refresh.
4. Mouse input and selection are not wired (the bidi inverse map is ready).
5. Shaping of non-fast-path rows still allocates inside cosmic-text (about 75 per
   new row).
6. The Inspector (roadmap step 6), the Scraper (7) and the minimal Hook (8) are not
   started; Windows 7 has no Backend yet.
