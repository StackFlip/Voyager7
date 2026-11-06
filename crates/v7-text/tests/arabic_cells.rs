#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::{fmt::Write, fs, path::PathBuf};
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{Cell as LogicalCell, RowLayout};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::{Attrs, Engine, Family, GlyphRun, Limits};

const FONT: &[u8] = include_bytes!("fonts/CascadiaMono.ttf");
const ARABIC: &str = "لمّا كان الاعتراف بالكرامة المتأصلة في جميع";
const FONT_HASH: &str = "0289c67964112d03f84f743eef9b2f51efd790270dfb01d22ebf4e16d5501511";
const GRID: Grid = Grid {
    columns: 80,
    cell_width: 12,
    cell_height: 32,
    origin_x: 0,
    origin_y: 0,
    baseline: 24,
    size_px: 20.48,
};
const FG: [u8; 4] = [230, 230, 230, 255];

fn logical_cells(text: &str) -> Vec<LogicalCell<'_>> {
    text.graphemes(true)
        .map(|text| LogicalCell { text, width: 1 })
        .collect()
}
fn attrs() -> Attrs<'static> {
    Attrs::new().family(Family::Name("Cascadia Mono"))
}

#[test]
fn joining_and_cluster_placement() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let mut row = RowLayout::new(80, 1024, 256);
    row.resolve(&logical_cells("ABC ببب XYZ"), true);
    row.shape(&mut engine, &attrs(), GRID.size_px, GRID.cell_width);
    let forms: Vec<_> = row
        .glyphs()
        .iter()
        .filter(|g| (4..7).contains(&g.logical_column))
        .map(|g| g.glyph.glyph_id())
        .collect();
    assert_eq!(forms.len(), 3);
    assert!(forms.windows(2).all(|p| p[0] != p[1]));
    let image = render(&mut engine, "ABC ببب XYZ", false);
    for boundary in [60_usize, 72] {
        assert!(
            (0..32)
                .any(|y| (boundary - 1..=boundary).all(|x| image.rgba()[(y * 960 + x) * 4] > 100)),
            "broken join at {boundary}"
        );
    }
    row.resolve(&logical_cells(ARABIC), true);
    row.shape(&mut engine, &attrs(), GRID.size_px, GRID.cell_width);
    assert!(row.glyphs().iter().all(|g| g.glyph.glyph_id() != 0));
    // The shadda and its base share a visual cell; relative offsets survive.
    let marked: Vec<_> = row
        .glyphs()
        .iter()
        .filter(|g| g.logical_column == 1)
        .collect();
    assert!(marked.len() >= 2);
    assert!(
        marked
            .iter()
            .all(|g| g.visual_column == row.logical_to_visual()[1])
    );
}

#[test]
#[ignore = "CPU golden candidates require owner approval"]
fn owner_line_candidates() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    for (name, text, before) in [
        (
            "bidi-english",
            "Whereas disregard and contempt for human rights have resulted",
            false,
        ),
        ("bidi-arabic", ARABIC, false),
        ("bidi-mixed", "File: مرحبا.txt", false),
        ("bidi-bat", "│ 1 │ هذا ملف تجريبي │", false),
        ("bidi-before", ARABIC, true),
    ] {
        let image = render(&mut engine, text, before);
        write_candidate(name, text, before, &image);
    }
}

/// Owner-approved per-cell bidi lines (2026-11-06). Pixels must match exactly.
#[test]
fn approved_bidi_goldens() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    for (name, text) in [
        (
            "bidi-english",
            "Whereas disregard and contempt for human rights have resulted",
        ),
        ("bidi-mixed", "File: مرحبا.txt"),
        ("bidi-bat", "│ 1 │ هذا ملف تجريبي │"),
    ] {
        let image = render(&mut engine, text, false);
        assert!(
            golden_matches(&root.join(format!("{name}.png")), &image),
            "{name} differs from its approved golden; regenerate candidates with --ignored"
        );
    }
}

fn golden_matches(path: &std::path::Path, image: &Compositor) -> bool {
    let file = fs::File::open(path).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    info.width == u32::from(image.width())
        && info.height == u32::from(image.height())
        && info.color_type == png::ColorType::Rgba
        && &bytes[..info.buffer_size()] == image.rgba()
}

fn render(engine: &mut Engine, text: &str, before: bool) -> Compositor {
    let height = if before { 64 } else { 32 };
    let mut image = Compositor::new(960, height);
    let mut cells = vec![
        Cell {
            content: Content::Empty,
            fg: FG,
            bg: [20, 24, 30, 255]
        };
        if before { 160 } else { 80 }
    ];
    for (column, cluster) in text.graphemes(true).enumerate() {
        if cluster == "│" {
            cells[column].content = Content::Sprite('│');
        }
    }
    image.render(engine, &cells, GRID);
    if before {
        isolated(engine, &mut image, "Before: strict LTR cells", 0);
        isolated(engine, &mut image, text, 32);
    } else {
        let mut row = RowLayout::new(80, 1024, 256);
        row.resolve(&logical_cells(text), true);
        row.shape(engine, &attrs(), GRID.size_px, GRID.cell_width);
        let logical = logical_cells(text);
        for anchored in row.glyphs() {
            if logical[usize::from(anchored.logical_column)].text == "│" {
                continue;
            }
            assert_ne!(anchored.glyph.glyph_id(), 0);
            image.overlay_glyph(
                engine,
                &anchored.glyph,
                (i32::from(anchored.visual_column) * 12, 0),
                GRID,
                FG,
            );
        }
    }
    image
}

fn isolated(engine: &mut Engine, image: &mut Compositor, text: &str, y: i32) {
    let mut run = GlyphRun::new(64);
    for (column, cluster) in text.graphemes(true).enumerate() {
        engine.shape(cluster, &attrs(), GRID.size_px, &mut run);
        let origin = run
            .glyphs()
            .iter()
            .map(v7_text::Glyph::x)
            .min_by(f32::total_cmp)
            .unwrap_or(0.0);
        #[allow(clippy::cast_possible_truncation)]
        let origin = origin.round() as i32;
        for glyph in run.glyphs() {
            assert_ne!(glyph.glyph_id(), 0);
            image.overlay_glyph(
                engine,
                glyph,
                (i32::try_from(column).unwrap() * 12 - origin, y),
                GRID,
                FG,
            );
        }
    }
}

fn write_candidate(name: &str, text: &str, before: bool, image: &Compositor) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden-candidates");
    fs::create_dir_all(&root).unwrap();
    let file = fs::File::create(root.join(format!("{name}.png"))).unwrap();
    let mut encoder = png::Encoder::new(file, u32::from(image.width()), u32::from(image.height()));
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(image.rgba())
        .unwrap();
    let mut hex = String::new();
    for b in text.as_bytes() {
        write!(hex, "{b:02x}").unwrap();
    }
    fs::write(root.join(format!("{name}.txt")), format!(
        "Approval: PENDING; CPU candidate only; test stays ignored until owner approval.\nInput UTF-8: {text}\nInput hex: {hex}\nFont: tests/fonts/CascadiaMono.ttf; Cascadia Mono Regular 2407.24, static subset.\nFont SHA256: {FONT_HASH}\nSource SHA256: 06520d032ec274fa5040b22c6f4a1d829081b24ba40b2da56dae89bf10c7b481\nSize: 20.48 px (15.36 pt); 12x32 px cells; baseline 24px; image 960x{}.\nScale: 1.0; 96 DPI; all coordinates physical pixels.\nBackend: CPU reference, v7-text + cosmic-text 0.19.0/swash; hinting disabled; box borders use cell sprites.\nOS: Linux x86_64.\nFG: e6e6e6ff; BG: 14181eff; straight RGBA8; encoded-sRGB source-over.\nStrict LTR before: {before}; before shapes isolated graphemes in logical columns, with label on first row.\nAfter: UAX #9 at LTR base; whole-cell L2 reorder; shape logical runs with joining; cluster anchored to leftmost covered visual cell, preserving internal offsets.\nRegenerate: cargo test -p v7-text --test arabic_cells -- --ignored\n", image.height())).unwrap();
}
