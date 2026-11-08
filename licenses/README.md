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
and `+list-colors` consume the same generated facts. The default color values in
`crates/v7-core/src/colors.rs` also come from pinned Ghostty and carry the same
MIT attribution. Rust color parsing and stream rewriting are our implementations.

[Third-party.txt](Third-party.txt) inventories the other third-party code that is
compiled into the shipped programs: what libghostty-vt bundles (uucode and its
Unicode data, the Hoehrmann UTF-8 decoder, Zig's standard library) and every
Rust crate in the Windows build graph (`cargo tree -e normal --target
x86_64-pc-windows-gnu` for voyager7, voyager7-console and voyager7-setup), with
the licence each is used under and the licence texts. Packaging appends it to
NOTICE. Regenerate the list when Cargo.lock changes.
