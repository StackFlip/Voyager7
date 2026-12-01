# Bundled data licenses

Ghostty config and keybind documentation, the X11 color-name data distributed
with Ghostty, and the temporary `+boo` animation frames come from the pinned
`vendor/ghostty` checkout. Copyright (c) 2024 Mitchell Hashimoto, Ghostty
contributors. The MIT notice is reproduced in [Ghostty-MIT.txt](Ghostty-MIT.txt)
and beside the generated data in `crates/voyager7/src/cli/data/LICENSE`.
`+boo` is included at the owner's request and will be removed later.
The generator extracts factual names and documentation/art only; all Rust
parsing, dispatch, console handling and animation playback are Voyager7 code.

The shared X11 table now lives in `crates/v7-core/src/colors.txt` so color config
and `+list-colors` consume the same generated facts (the executable embeds it
deflated, as `crates/v7-core/data/colors.z`). The default color values in
`crates/v7-core/src/colors.rs` also come from pinned Ghostty and carry the same
MIT attribution. Rust color parsing and stream rewriting are our implementations.

The Nerd Font icon constraints in `crates/v7-text/src/nerd_font/` (the
scale/align rules and the per-code-point table) are ported from the same pinned
Ghostty (`src/font/Glyph.zig`, `src/font/nerd_font_tables.zig`,
`src/renderer/cell.zig`), MIT. `scripts/nerd-font-table.py` regenerates
`table.rs` from `vendor/ghostty`; Ghostty in turn generated its table from the
Nerd Fonts v3.4.0 font-patcher (MIT, Copyright (c) 2014 Ryan L McIntyre).

The built-in colour themes (`crates/v7-core/data/themes.v7t.z`, ADR 0016) are
data, packed by `cargo xtask themes` from two SHA-256-pinned sources: the
iTerm2-Color-Schemes release Ghostty v1.4.0 pins
(`ghostty-themes-release-20261019-151001-86a776d.tgz`, MIT, Mark Badolato;
each theme's copyright belongs to its author) and Windows Terminal
v1.25.3131.0's `defaults.json` for Campbell, Campbell Powershell and Vintage (MIT,
Microsoft), checked in as `crates/v7-core/data/themes/`. The `+list-themes`
sample text and `lorem_ipsum.txt` are Ghostty's (MIT). The notices are in
[Third-party.txt](Third-party.txt).

[Third-party.txt](Third-party.txt) inventories the other third-party code that is
compiled into the shipped programs: what libghostty-vt bundles (uucode and its
Unicode data, the Hoehrmann UTF-8 decoder, Zig's standard library) and every
Rust crate in the Windows build graph (`cargo tree -e normal --target
x86_64-pc-windows-gnu` for voyager7, voyager7-console, voyager7-setup, v7-hook and v7-defterm), with
the licence each is used under and the licence texts. Packaging appends it to
NOTICE. Regenerate the list when Cargo.lock changes.
