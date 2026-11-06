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

Arabic policy implementation (owner-approved proposal, ADR 0007) now uses visible
soft-wrap paragraphs for pure-RTL base selection, erased-cell right alignment,
strong-L Unicode borders, alternate-screen/prompt exceptions, configuration and
joining context. Paragraph-wide levels remain deferred. The approved goldens
remain exact; the right-aligned Arabic golden is proved to be a 38-cell shift.

The owner approved `udhr-head`, `bidi-prompt-mixed` and `bidi-wrap-join`; they live
in `crates/v7-text/tests/golden/` and `approved_paragraph_goldens` checks them.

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
