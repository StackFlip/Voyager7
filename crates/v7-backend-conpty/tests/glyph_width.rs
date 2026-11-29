#![allow(clippy::unwrap_used)]
//! The bundled `OpenConsole` is asked to measure text with `wcswidth`
//! (`PSEUDOCONSOLE_GLYPH_WIDTH_WCSWIDTH`) because that is what
//! libghostty-vt does behind `ConPTY`. If these widths change (mode 2027
//! on by default, a `grapheme-width-method`), the flag must change too.
use v7_backend_conpty::{GLYPH_WIDTH_MASK, GLYPH_WIDTH_WCSWIDTH, bundled_flags};
use v7_vt::Terminal;

/// The column after printing `text` at the start of a fresh line.
fn advance(text: &str) -> u16 {
    let mut terminal = Terminal::new(80, 4).unwrap();
    terminal.write(text.as_bytes());
    terminal.cursor_position().unwrap().0
}

#[test]
fn libghostty_vt_measures_like_wcswidth_behind_conpty() {
    // Mode 2027 (grapheme clustering) is off unless a program sets it, and
    // OpenConsole never forwards DECSET 2027.
    assert!(!Terminal::new(80, 4).unwrap().mode(2027));
    // A codepoint's own width; zero-width codepoints join it.
    assert_eq!(advance("a\u{301}"), 1);
    // VS16 does not widen a text-default emoji (graphemes would: 2).
    assert_eq!(advance("\u{2764}\u{fe0f}"), 1);
    // A skin-tone modifier keeps its own width (graphemes: 2).
    assert_eq!(advance("\u{1f44d}\u{1f3fd}"), 4);
    // ZWJ joins nothing: man, woman, girl (graphemes: 2).
    assert_eq!(advance("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"), 6);
    // East Asian wide stays wide.
    assert_eq!(advance("\u{4e2d}"), 2);
}

#[test]
fn the_bundled_console_uses_wcswidth_unless_a_caller_chose() {
    assert_eq!(bundled_flags(0), GLYPH_WIDTH_WCSWIDTH);
    // PSEUDOCONSOLE_INHERIT_CURSOR is kept.
    assert_eq!(bundled_flags(1), 1 | GLYPH_WIDTH_WCSWIDTH);
    // An explicit graphemes (0x08) or console (0x18) choice wins.
    assert_eq!(bundled_flags(0x08), 0x08);
    assert_eq!(bundled_flags(0x18), 0x18);
    assert_eq!(
        GLYPH_WIDTH_WCSWIDTH & GLYPH_WIDTH_MASK,
        GLYPH_WIDTH_WCSWIDTH
    );
}
