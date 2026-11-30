//! Differential checks for release-audit performance changes: each compares
//! the shipped result with the previous algorithm, kept here as a reference,
//! on mixed scripts, emoji, right-to-left and Nerd Font text.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{Base, Cell, Context, Mode, RowLayout};
use v7_text::{Attrs, Engine, Family, GlyphRun, Limits};

const LATIN: &[u8] = include_bytes!("fonts/Latin.ttf");
const ARABIC: &[u8] = include_bytes!("fonts/Arabic.ttf");
const CASCADIA: &[u8] = include_bytes!("fonts/CascadiaMono-Latin.ttf");
const CJK: &[u8] = include_bytes!("fonts/CJK.otf");
const NERD: &[u8] = include_bytes!("fonts/SymbolsNerdFont-Subset.ttf");

/// Rows that hit the simple path, the shaped path, missing glyphs, bidi
/// embeddings, combining marks, ZWJ emoji, Nerd Font private-use symbols
/// and wide CJK.
const ROWS: &[&str] = &[
    "Hello",
    "Hello ABCxyz",
    "",
    " ",
    "السلام عليكم",
    "لا بب لا",
    "abc السلام xyz عليكم 123",
    "Hello 😀 world",
    "👩‍👩‍👧‍👦 family ❤️ 🇯🇵",
    "日本語のテキスト",
    "中文 mixed 日本 Latin",
    "\u{e0a0} \u{f115} \u{e62b} git main",
    "\u{f07b} folder \u{e0b0}\u{e0b1} \u{f489}",
    "e\u{301}\u{302} a\u{308} n\u{303}",
    "\u{202b}RTL embed\u{202c} and \u{202a}السلام\u{202c}",
    "\u{2067}isolate عليكم\u{2069} done",
    "Ωμέγα Кириллица ᚠᚢᚦ ∀x∈ℝ",
    "tab\tand\u{a0}nbsp",
    "zero\u{200b}width\u{200d}joiner",
    "שלום עולם mixed עברית",
    "🏳️‍🌈 السلام 😀 Hello \u{e0a0} 日本",
];

fn families() -> [Option<&'static str>; 4] {
    [
        None,
        Some("Noto Sans"),
        Some("Noto Sans Arabic"),
        Some("Cascadia Mono"),
    ]
}

/// The missing-cluster scan as it was before the zero-glyph guard (N8).
fn missing_reference(text: &str, run: &GlyphRun) -> Vec<core::ops::Range<u32>> {
    let mut out = Vec::new();
    for (offset, cluster) in text.grapheme_indices(true) {
        let end = u32::try_from(offset + cluster.len()).unwrap();
        let offset = u32::try_from(offset).unwrap();
        if run.glyphs().iter().any(|g| {
            let c = g.cluster();
            g.glyph_id() == 0 && c.start < end && c.end > offset
        }) {
            out.push(offset..end);
        }
    }
    out
}

#[test]
fn missing_clusters_match_the_unguarded_scan() {
    let mut engine = Engine::new(&[LATIN, ARABIC, CASCADIA, CJK, NERD], Limits::default()).unwrap();
    let mut run = GlyphRun::new(512);
    let mut with_missing = 0;
    for family in families() {
        let attrs = family.map_or_else(Attrs::new, |name| Attrs::new().family(Family::Name(name)));
        for row in ROWS {
            for size in [12.0, 16.0, 23.5] {
                engine.shape(row, &attrs, size, &mut run);
                let expected = missing_reference(row, &run);
                assert_eq!(
                    run.missing_clusters(),
                    expected.as_slice(),
                    "{row:?} {family:?} {size}"
                );
                with_missing += usize::from(!expected.is_empty());
            }
        }
    }
    // The corpus exercises both sides of the guard.
    assert!(with_missing > 0);
}

fn cells(text: &str) -> Vec<Cell<'_>> {
    text.graphemes(true)
        .map(|text| {
            let wide = text
                .chars()
                .next()
                .is_some_and(|c| matches!(c, '\u{1100}'..='\u{115f}' | '\u{2e80}'..='\u{a4cf}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}' | '\u{1f300}'..='\u{1faff}'));
            Cell {
                text,
                width: if wide { 2 } else { 1 },
            }
        })
        .collect()
}

/// The cell a shaped cluster anchors to, as the linear reverse search found it
/// before the `partition_point` lookup (N10): the last cell starting at or
/// before the cluster, in the shaped text (a 3-byte direction mark, the
/// context before, then each cell's text, " " for an empty one).
fn anchor_reference(cells: &[Cell<'_>], prefix: usize, cluster_start: u32) -> Option<u16> {
    let mut byte = 3 + prefix;
    let mut column = 0_u16;
    let mut found = None;
    for cell in cells {
        if byte <= cluster_start as usize {
            found = Some(column);
        }
        byte += if cell.text.is_empty() {
            1
        } else {
            cell.text.len()
        };
        column += u16::from(cell.width);
    }
    found
}

#[test]
fn anchored_columns_match_the_linear_search() {
    let mut engine = Engine::new(&[LATIN, ARABIC, CASCADIA, CJK, NERD], Limits::default()).unwrap();
    let mut row = RowLayout::new(256, 4096, 1024);
    let contexts = [
        (None, None),
        (Some("ل"), Some("ا")),
        (Some("abc"), Some("😀")),
    ];
    let mut glyphs = 0;
    for family in families() {
        let attrs = family.map_or_else(Attrs::new, |name| Attrs::new().family(Family::Name(name)));
        // Grid cells never hold segment separators (tab).
        for text in ROWS.iter().filter(|text| !text.contains('\t')) {
            let input = cells(text);
            for base in [Base::Ltr, Base::Rtl] {
                for (before, after) in contexts {
                    row.resolve(&input, Mode::Implicit(base), Context { before, after });
                    row.shape(&mut engine, &attrs, 16.0, 10);
                    let ligature = before == Some("ل") && text.starts_with(['ا', 'أ', 'إ', 'آ']);
                    let prefix = before.map_or(0, str::len) + usize::from(ligature) * 3;
                    for anchored in row.glyphs() {
                        let expected =
                            anchor_reference(&input, prefix, anchored.glyph.cluster().start);
                        assert_eq!(
                            Some(anchored.logical_column),
                            expected,
                            "{text:?} {family:?} {base:?} {before:?}"
                        );
                        glyphs += 1;
                    }
                }
            }
        }
    }
    assert!(glyphs > 1000);
}
