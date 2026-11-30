//! Differential checks for release-audit performance changes: each compares
//! the shipped result with the previous algorithm, kept here as a reference,
//! on mixed scripts, emoji, right-to-left and Nerd Font text.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{Base, Cell, Context, Mode, RowLayout};
use v7_text::discovery::{self, Face, Index};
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

/// `discovery::candidates` as it was before the bitset dedupe (N11), with a
/// linear `contains` on the output.
fn candidates_reference(
    index: &Index,
    cluster: &str,
    configured: &str,
    users: &[&str],
) -> Vec<usize> {
    fn append(index: &Index, cluster: &str, family: &str, sidecar: bool, out: &mut Vec<usize>) {
        for (i, face) in index.faces.iter().enumerate() {
            if face.sidecar == sidecar
                && face.family.eq_ignore_ascii_case(family)
                && face.may_cover(cluster)
                && !out.contains(&i)
            {
                out.push(i);
            }
        }
    }
    let mut out = Vec::new();
    for family in core::iter::once(configured)
        .chain(core::iter::once("Consolas"))
        .chain(users.iter().copied())
    {
        if family.eq_ignore_ascii_case(configured) {
            append(index, cluster, family, true, &mut out);
        }
        append(index, cluster, family, false, &mut out);
    }
    let emoji = discovery::emoji_presentation(cluster);
    if !emoji && discovery::nerd_font_symbol(cluster) {
        append(index, cluster, discovery::SYMBOLS_FAMILY, true, &mut out);
        append(index, cluster, discovery::SYMBOLS_FAMILY, false, &mut out);
        append(index, cluster, discovery::NERD_FONT_FAMILY, true, &mut out);
    }
    let noto = index
        .faces
        .iter()
        .any(|f| f.sidecar && f.family == "Noto Color Emoji");
    if emoji && noto {
        if index
            .faces
            .iter()
            .any(|f| !f.sidecar && f.family == "Segoe UI Emoji")
        {
            append(index, cluster, "Segoe UI Emoji", false, &mut out);
        } else {
            append(index, cluster, "Noto Color Emoji", true, &mut out);
        }
    }
    for family in discovery::platform_families(cluster) {
        append(index, cluster, family, false, &mut out);
    }
    if emoji && noto {
        append(index, cluster, "Noto Color Emoji", true, &mut out);
    }
    for sidecar in [false, true] {
        for (i, face) in index.faces.iter().enumerate() {
            if sidecar && matches!(face.family.as_str(), "Noto Color Emoji" | "Noto Emoji") {
                continue;
            }
            if face.sidecar == sidecar && face.may_cover(cluster) && !out.contains(&i) {
                out.push(i);
            }
        }
    }
    let families = if emoji {
        ["Noto Color Emoji", "Noto Emoji"]
    } else {
        ["Noto Emoji", "Noto Color Emoji"]
    };
    for family in families {
        append(index, cluster, family, true, &mut out);
    }
    out
}

/// A small deterministic generator (xorshift64*), so failures reproduce.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }
}

#[test]
fn candidate_order_matches_the_linear_dedupe() {
    const FAMILIES: &[&str] = &[
        "Consolas",
        "consolas",
        "Cascadia Mono",
        "User",
        "Segoe UI Emoji",
        "Segoe UI Symbol",
        "Noto Color Emoji",
        "Noto Emoji",
        "Symbols Nerd Font",
        "Cascadia Mono NF",
        "Microsoft YaHei",
        "MS Gothic",
        "Segoe UI",
        "Arial",
        "Tahoma",
        "Other",
    ];
    let mut clusters: Vec<&str> = ROWS.iter().flat_map(|row| row.graphemes(true)).collect();
    clusters.extend([
        "♥",
        "♥\u{fe0e}",
        "♥\u{fe0f}",
        "1\u{fe0f}\u{20e3}",
        "⚡",
        "\u{23fb}",
        "\u{f0001}",
        "\u{2b58}",
    ]);
    let mut rng = Rng(0x7a11_0b5e_d00d_f00d);
    let mut nonempty = 0;
    for size in [0, 1, 5, 40, 300, 4096] {
        let index = Index {
            signature: 0,
            faces: (0..size)
                .map(|i| Face {
                    family: FAMILIES[rng.below(FAMILIES.len())].into(),
                    path: format!("{i}.ttf"),
                    index: 0,
                    style: 0,
                    coverage: if rng.below(4) == 0 {
                        [0; 4]
                    } else {
                        [rng.next(), rng.next(), rng.next(), rng.next()]
                    },
                    sidecar: rng.below(3) == 0,
                })
                .collect(),
        };
        let configured = ["Cascadia Mono", "Consolas", "Noto Color Emoji", "Missing"];
        let users: [&[&str]; 3] = [&[], &["User"], &["Other", "Consolas", "Segoe UI Emoji"]];
        // The reference is quadratic; sample the full-cap index sparsely.
        let step = if size > 1000 { 40 } else { 1 };
        for cluster in clusters.iter().step_by(step) {
            for configured in configured.iter().take(if size > 1000 { 1 } else { 4 }) {
                for users in users.iter().skip(if size > 1000 { 2 } else { 0 }) {
                    let expected = candidates_reference(&index, cluster, configured, users);
                    assert_eq!(
                        discovery::candidates(&index, cluster, configured, users),
                        expected,
                        "{size} {cluster:?} {configured} {users:?}"
                    );
                    nonempty += usize::from(!expected.is_empty());
                }
            }
        }
    }
    assert!(nonempty > 0);
}

/// `discovery::supports_text` as it was before the single parse (N11).
fn supports_text_reference(data: &[u8], index: u32, cluster: &str) -> bool {
    if !discovery::supports(data, index, cluster) {
        return false;
    }
    let Ok(face) = ttf_parser::Face::parse(data, index) else {
        return false;
    };
    if cluster.is_empty() || cluster.len() > 256 {
        return false;
    }
    let font = harfrust::FontRef::from_index(data, index).unwrap();
    let shaper_data = harfrust::ShaperData::new(&font);
    let shaper = shaper_data.shaper(&font).build();
    let mut buffer = harfrust::UnicodeBuffer::new();
    buffer.push_str(cluster);
    buffer.guess_segment_properties();
    let output = shaper.shape(buffer, &[]);
    !output.glyph_infos().is_empty()
        && output.glyph_infos().iter().all(|g| {
            u16::try_from(g.glyph_id).is_ok_and(|id| {
                let glyph = ttf_parser::GlyphId(id);
                id != 0
                    && !face.is_color_glyph(glyph)
                    && face.glyph_raster_image(glyph, u16::MAX).is_none()
                    && face.glyph_svg_image(glyph).is_none()
            })
        })
}

#[test]
fn text_support_matches_the_double_parse() {
    const EMOJI: &[u8] = include_bytes!("golden-fixtures/CosmicTestEmoji.ttf");
    let mut clusters: Vec<&str> = ROWS.iter().flat_map(|row| row.graphemes(true)).collect();
    clusters.extend([
        "",
        "H",
        "♥\u{fe0e}",
        "😀\u{fe0e}",
        "لا",
        "A".repeat(300).leak(),
    ]);
    let mut supported = 0;
    for font in [LATIN, ARABIC, CASCADIA, CJK, NERD, EMOJI, &[0_u8; 16]] {
        for index in [0, 1] {
            for cluster in &clusters {
                let expected = supports_text_reference(font, index, cluster);
                assert_eq!(
                    discovery::supports_text(font, index, cluster),
                    expected,
                    "{cluster:?} {index}"
                );
                supported += usize::from(expected);
            }
        }
    }
    assert!(supported > 0);
}
