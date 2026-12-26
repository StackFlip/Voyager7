#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::{fmt::Write, fs, path::PathBuf};
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{Base, Cell as LogicalCell, RowLayout};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::{Attrs, Engine, Family, GlyphRun, Limits};

const FONT: &[u8] = include_bytes!("fonts/CascadiaMono.ttf");
const ARABIC: &str = "لمّا كان الاعتراف بالكرامة المتأصلة في جميع";
const FONT_HASH: &str = "515b844e0d138f42e5891764d9ba8a029496049271fc93c909cc21dab3e5c64f";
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
    row.resolve(
        &logical_cells("ABC ببب XYZ"),
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    row.shape(&mut engine, &attrs(), GRID.size_px, GRID.cell_width);
    let forms: Vec<_> = row
        .glyphs()
        .iter()
        .filter(|g| (4..7).contains(&g.logical_column))
        .map(|g| g.glyph.glyph_id())
        .collect();
    assert_eq!(forms.len(), 3);
    assert!(forms.windows(2).all(|p| p[0] != p[1]));
    let image = render(&mut engine, "ABC ببب XYZ", false, Base::Ltr);
    for boundary in [60_usize, 72] {
        assert!(
            (32..64)
                .any(|y| (boundary - 1..=boundary).all(|x| image.rgba()[(y * 960 + x) * 4] > 100)),
            "broken join at {boundary}"
        );
    }
    row.resolve(
        &logical_cells(ARABIC),
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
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
#[ignore = "writes review candidates; approved copies live in tests/golden"]
fn owner_line_candidates() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let hinting = v7_text::RasterHinting::Enabled;
    engine.set_raster_hinting(hinting);
    let image = render(&mut engine, ARABIC, false, Base::Ltr);
    write_candidate("bidi-arabic", ARABIC, false, &image, hinting);
    let border = "│ علا مرحبا │";
    let image = render(&mut engine, border, false, Base::Ltr);
    write_candidate("bidi-ligature-border", border, false, &image, hinting);
}

/// Owner-approved per-cell bidi lines (2026-11-06). Pixels must match exactly.
#[test]
fn approved_bidi_goldens() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut differing = Vec::new();
    for (name, text) in [
        (
            "bidi-english",
            "Whereas disregard and contempt for human rights have resulted",
        ),
        ("bidi-mixed", "File: مرحبا.txt"),
        ("bidi-bat", "│ 1 │ هذا ملف تجريبي │"),
        ("bidi-ligature-border", "│ علا مرحبا │"),
        ("bidi-arabic", ARABIC),
    ] {
        let image = render(&mut engine, text, false, Base::Ltr);
        if !golden_matches(&root.join(format!("{name}.png")), &image) {
            differing.push(name);
        }
    }
    assert!(
        differing.is_empty(),
        "{differing:?} differ from their approved goldens; regenerate candidates with --ignored"
    );
}

fn golden_matches(path: &std::path::Path, image: &Compositor) -> bool {
    let file = fs::File::open(path).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    let actual = if image.height() == 96 && info.height == 32 {
        let margin = usize::from(image.width()) * 32 * 4;
        for pixels in [&image.rgba()[..margin], &image.rgba()[margin * 2..]] {
            assert!(
                pixels.chunks_exact(4).all(|p| p == [20, 24, 30, 255]),
                "unexpected ink in margin"
            );
        }
        &image.rgba()[margin..margin * 2]
    } else {
        image.rgba()
    };
    info.width == u32::from(image.width())
        && usize::try_from(info.height).unwrap() * usize::from(image.width()) * 4 == actual.len()
        && info.color_type == png::ColorType::Rgba
        && &bytes[..info.buffer_size()] == actual
}

fn render(engine: &mut Engine, text: &str, before: bool, base: Base) -> Compositor {
    render_selection(engine, text, before, base, None)
}
fn render_selection(
    engine: &mut Engine,
    text: &str,
    before: bool,
    base: Base,
    selection: Option<core::ops::Range<u16>>,
) -> Compositor {
    let height = if before { 64 } else { 96 };
    let mut image = Compositor::new(960, height);
    let mut cells = vec![
        Cell {
            content: Content::Empty,
            fg: FG,
            bg: [20, 24, 30, 255]
        };
        if before { 160 } else { 240 }
    ];
    for (column, cluster) in text.graphemes(true).enumerate() {
        if cluster == "│" {
            cells[column + if before { 0 } else { 80 }].content = Content::Sprite('│');
        }
    }
    if let Some(selection) = selection {
        let mut logical = logical_cells(text);
        logical.resize(80, LogicalCell { text: "", width: 1 });
        let mut layout = RowLayout::new(80, 1024, 256);
        layout.resolve(
            &logical,
            v7_text::bidi::Mode::Implicit(base),
            v7_text::bidi::Context::default(),
        );
        for column in selection {
            cells[80 + usize::from(layout.logical_to_visual()[usize::from(column)])].bg =
                [46, 82, 140, 255];
        }
    }
    image.render(engine, &cells, GRID);
    if before {
        isolated(engine, &mut image, "Before: strict LTR cells", 0);
        isolated(engine, &mut image, text, 32);
    } else {
        let mut row = RowLayout::new(80, 1024, 256);
        row.resolve(
            &{
                let mut cells = logical_cells(text);
                cells.resize(80, LogicalCell { text: "", width: 1 });
                cells
            },
            v7_text::bidi::Mode::Implicit(base),
            v7_text::bidi::Context::default(),
        );
        row.shape(engine, &attrs(), GRID.size_px, GRID.cell_width);
        let logical = logical_cells(text);
        for anchored in row.glyphs() {
            if logical
                .get(usize::from(anchored.logical_column))
                .is_none_or(|cell| cell.text == "│")
            {
                continue;
            }
            assert_ne!(anchored.glyph.glyph_id(), 0);
            image.overlay_glyph(
                engine,
                &anchored.glyph,
                (i32::from(anchored.visual_column) * 12, 32),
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

fn write_candidate(
    name: &str,
    text: &str,
    before: bool,
    image: &Compositor,
    hinting: v7_text::RasterHinting,
) {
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
        "Approval: PENDING owner review; CPU candidate; copy to tests/golden only after approval.\nInput UTF-8: {text}\nInput hex: {hex}\nFont: tests/fonts/CascadiaMono.ttf; Cascadia Mono Regular 2407.24, static subset.\nFont SHA256: {FONT_HASH}\nSource SHA256: 06520d032ec274fa5040b22c6f4a1d829081b24ba40b2da56dae89bf10c7b481\nSize: 20.48 px (15.36 pt); 12x32 px cells; baseline 24px; image 960x{}.\nScale: 1.0; 96 DPI; all coordinates physical pixels.\nBackend: CPU reference, v7-text + cosmic-text 0.19.0/swash; layout hinting disabled; raster hinting {hinting:?}; box borders use cell sprites.\nOS: Linux x86_64.\nFG: e6e6e6ff; BG: 14181eff; straight RGBA8; encoded-sRGB source-over.\nStrict LTR before: {before}; before shapes isolated graphemes in logical columns, with label on first row.\nAfter: UAX #9 at LTR base; whole-cell L2 reorder; shape logical runs with joining; overlapping shaped clusters placed as a group; spare RTL width filled with kashida on a joined side, split evenly when neither side joins; cell maps unchanged.\nRegenerate: cargo test -p v7-text --test arabic_cells -- --ignored\n", image.height())).unwrap();
}

#[test]
fn lam_alef_group_preserves_offsets_columns_and_maps() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let mut run = v7_text::GlyphRun::new(8);
    engine.shape("ـ", &attrs(), GRID.size_px, &mut run);
    let kashida = run.glyphs()[0].glyph_id();
    assert_ne!(kashida, 0, "the test font must carry U+0640");
    for text in ["لا", "علا", "الاعتراف", "│ لا │", "│ علا مرحبا │"]
    {
        let cells = logical_cells(text);
        let mut row = RowLayout::new(80, 1024, 256);
        row.resolve(
            &cells,
            v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
            v7_text::bidi::Context::default(),
        );
        let maps = (
            row.logical_to_visual().to_vec(),
            row.visual_to_logical().to_vec(),
        );
        row.shape(&mut engine, &attrs(), GRID.size_px, GRID.cell_width);
        let lam = cells
            .windows(2)
            .position(|p| p[0].text == "ل" && p[1].text == "ا")
            .unwrap();
        let in_group = |g: &&v7_text::bidi::AnchoredGlyph| {
            usize::from(g.logical_column) == lam || usize::from(g.logical_column) == lam + 1
        };
        let (stretched, origins): (Vec<_>, Vec<_>) = row
            .glyphs()
            .iter()
            .filter(in_group)
            .map(|g| {
                let x = f32::from(g.visual_column) * 12.0 + g.glyph.x();
                (g.glyph.glyph_id() == kashida, x)
            })
            .partition(|&(is_kashida, _)| is_kashida);
        let stretched: Vec<f32> = stretched.into_iter().map(|(_, x)| x).collect();
        let origins: Vec<f32> = origins.into_iter().map(|(_, x)| x).collect();
        assert_eq!(origins.len(), 2);
        assert!(
            (origins[0] - origins[1]).abs() < 0.001,
            "{text}: {origins:?}"
        );
        // Joined to ain on its right, the artwork takes the left cell and a
        // kashida fills the right cell up to the ain. Joined to nothing, the
        // spare width splits evenly and nothing is stretched.
        let joined = text.contains("علا");
        let lam_cell = f32::from(maps.0[lam]) * 12.0;
        let expected = lam_cell - if joined { 12.0 } else { 6.0 };
        assert!(
            (origins[0] - expected).abs() < 0.001,
            "{text}: {origins:?} != {expected}"
        );
        let expected_kashida: &[f32] = if joined { &[lam_cell] } else { &[] };
        assert_eq!(stretched, expected_kashida, "{text}");
        assert_eq!(row.logical_to_visual(), maps.0);
        assert_eq!(row.visual_to_logical(), maps.1);
        for glyph in row.glyphs() {
            if cells[usize::from(glyph.logical_column)].text == "│" {
                assert_eq!(glyph.visual_column, glyph.logical_column);
                assert!(glyph.glyph.x().abs() < 0.001);
            }
        }
        if text.contains("علا") {
            let image = render(&mut engine, text, false, Base::Ltr);
            let boundary = usize::from(maps.0[lam]) * 12 + 12;
            assert!(
                (32..64)
                    .any(|y| (boundary - 1..=boundary)
                        .all(|x| image.rgba()[(y * 960 + x) * 4] > 100)),
                "ain must join lam"
            );
        }
    }
}

#[path = "../examples/support/page.rs"]
mod page;

fn decoded(path: &std::path::Path) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    bytes.truncate(info.buffer_size());
    bytes
}

fn translated_arabic() -> Compositor {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let image = render(&mut engine, ARABIC, false, Base::Rtl);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let approved = decoded(&root.join("bidi-arabic.png"));
    let shift = 38 * 12;
    let mut expected = vec![0; approved.len()];
    for y in 0..32 {
        for x in 0..960 {
            let p = (y * 960 + x) * 4;
            if x < shift {
                expected[p..p + 4].copy_from_slice(&[20, 24, 30, 255]);
            } else {
                let source = (y * 960 + x - shift) * 4;
                expected[p..p + 4].copy_from_slice(&approved[source..source + 4]);
            }
        }
    }
    let actual = &image.rgba()[960 * 32 * 4..960 * 64 * 4];
    assert!(actual == expected, "translation differs");
    image
}

#[test]
fn arabic_rtl_is_only_a_whole_cell_translation() {
    let image = translated_arabic();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/bidi-arabic-rtl.png");
    assert!(golden_matches(&path, &image));
}

#[test]
#[ignore = "creates the translation only after proving equivalence; never overwrites"]
fn create_arabic_rtl_translation() {
    let image = translated_arabic();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    if root.join("bidi-arabic-rtl.png").exists() {
        assert!(golden_matches(&root.join("bidi-arabic-rtl.png"), &image));
        return;
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("bidi-arabic-rtl.png"))
        .unwrap();
    let mut encoder = png::Encoder::new(file, 960, 32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&image.rgba()[960 * 32 * 4..960 * 64 * 4])
        .unwrap();
    fs::write(root.join("bidi-arabic-rtl.txt"), "Approval: owner approved whole-cell alignment only (2026-11-06).\nPixels equal bidi-arabic.png translated RIGHT 38 cells = 456 pixels; no shaping changes.\nVerified by arabic_rtl_is_only_a_whole_cell_translation.\nGeometry, colors and source provenance: bidi-arabic.txt.\n").unwrap();
}

#[test]
#[ignore = "writes review candidates; approved copies live in tests/golden"]
fn paragraph_candidates() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    for (name, text) in [
        (
            "udhr-head",
            concat!(
                include_str!("golden-fixtures/udhr-arabic.txt"),
                "\n1. كلُّ شخص"
            ),
        ),
        ("bidi-prompt-mixed", "sal@host:~$ مرحبا"),
    ] {
        let (image, missing) = page::render(&mut engine, &attrs(), text, GRID);
        assert_eq!(missing, 0);
        write_candidate(name, text, false, &image, v7_text::RasterHinting::Enabled);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden-candidates");
        let path = root.join(format!("{name}.txt"));
        let provenance = fs::read_to_string(&path).unwrap().replace("After: UAX #9 at LTR base;", "After: ADR 0007 auto base per hard line, erased cells to 80 columns, page composited with margin rows; UAX #9 row levels;");
        fs::write(path, provenance).unwrap();
    }
}

/// Owner-approved ADR 0007 page images (2026-11-06). Pixels must match exactly.
#[test]
fn approved_paragraph_goldens() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let udhr = concat!(
        include_str!("golden-fixtures/udhr-arabic.txt"),
        "\n1. كلُّ شخص"
    );
    let mut differing = Vec::new();
    for (name, text, columns) in [
        ("udhr-head", udhr, GRID.columns),
        ("bidi-prompt-mixed", "sal@host:~$ مرحبا", GRID.columns),
        ("bidi-wrap-join", "خلال", 2),
    ] {
        let grid = Grid { columns, ..GRID };
        let (image, missing) = page::render(&mut engine, &attrs(), text, grid);
        assert_eq!(missing, 0);
        if !golden_matches(&root.join(format!("{name}.png")), &image) {
            differing.push(name);
        }
    }
    assert!(
        differing.is_empty(),
        "{differing:?} differ from their approved goldens; regenerate candidates with --ignored"
    );
}

#[test]
fn wrap_context_changes_forms_without_cross_row_ligatures_or_maps() {
    use v7_text::bidi::{Context, Mode};
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    for (text, context) in [
        (
            "خل",
            Context {
                before: None,
                after: Some("ا"),
            },
        ),
        (
            "ال",
            Context {
                before: Some("ل"),
                after: None,
            },
        ),
    ] {
        let mut layout = RowLayout::new(2, 128, 64);
        layout.resolve(
            &logical_cells(text),
            Mode::Implicit(Base::Rtl),
            Context::default(),
        );
        layout.shape(&mut engine, &attrs(), 20.48, 12);
        let isolated: Vec<_> = layout.glyphs().iter().map(|g| g.glyph.glyph_id()).collect();
        let maps = layout.logical_to_visual().to_vec();
        layout.resolve(&logical_cells(text), Mode::Implicit(Base::Rtl), context);
        layout.shape(&mut engine, &attrs(), 20.48, 12);
        assert_eq!(layout.logical_to_visual(), maps);
        assert!(
            layout
                .glyphs()
                .iter()
                .all(|g| g.logical_column < 2 && g.glyph.glyph_id() != 0)
        );
        assert!(layout.glyphs().iter().any(|g| g.logical_column == 0));
        assert!(layout.glyphs().iter().any(|g| g.logical_column == 1));
        let joined: Vec<_> = layout.glyphs().iter().map(|g| g.glyph.glyph_id()).collect();
        assert_ne!(isolated, joined, "{text}");
    }
}

#[test]
fn zwnj_side_gets_no_kashida() {
    use v7_text::bidi::{Context, Mode};
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    // Cells wider than the glyphs leave spare width, which a joined side fills with kashida.
    let mut glyph_ids = |text: &str, context: Context<'_>| {
        let mut layout = RowLayout::new(4, 128, 64);
        layout.resolve(&logical_cells(text), Mode::Implicit(Base::Rtl), context);
        layout.shape(&mut engine, &attrs(), GRID.size_px, 20);
        layout
            .glyphs()
            .iter()
            .map(|g| g.glyph.glyph_id())
            .collect::<Vec<_>>()
    };
    let kashida = glyph_ids("\u{640}", Context::default())[0];
    let before = |text| Context {
        before: Some(text),
        after: None,
    };
    assert!(glyph_ids("بب", Context::default()).contains(&kashida));
    assert!(glyph_ids("ب", before("ب")).contains(&kashida));
    // ZWNJ stays in the cell of the letter before it and ends that letter's joining,
    // within a row and across a soft wrap.
    assert!(!glyph_ids("ب\u{200c}ب", Context::default()).contains(&kashida));
    assert!(!glyph_ids("ب", before("ب\u{200c}")).contains(&kashida));
}

#[test]
#[ignore = "writes a review candidate; the approved copy lives in tests/golden"]
fn wrap_join_candidate() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let grid = Grid { columns: 2, ..GRID };
    let (image, missing) = page::render(&mut engine, &attrs(), "خلال", grid);
    assert_eq!(missing, 0);
    write_candidate(
        "bidi-wrap-join",
        "خلال",
        false,
        &image,
        v7_text::RasterHinting::Enabled,
    );
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden-candidates/bidi-wrap-join.txt");
    let provenance = fs::read_to_string(&path).unwrap()
        .replace("image 960x", "image 24x")
        .replace("After: UAX #9 at LTR base;", "After: ADR 0007 RTL base, two columns, soft wrap خل / ال, neighbouring edge graphemes with ZWJ preventing cross-row lam-alef ligation; page margins; UAX #9 row levels;");
    fs::write(path, provenance).unwrap();
}

#[test]
#[ignore = "writes a review candidate; the approved copy lives in tests/golden"]
fn selection_candidate() {
    let text = "ABC ببب XYZ";
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let image = render_selection(&mut engine, text, false, Base::Ltr, Some(0..6));
    write_candidate(
        "bidi-selection",
        text,
        false,
        &image,
        v7_text::RasterHinting::Enabled,
    );
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden-candidates/bidi-selection.txt");
    let mut provenance = fs::read_to_string(&path).unwrap();
    provenance.push_str("Selection: logical cells [0,6), blue [46,82,140,255] per mapped visual cell before glyphs; non-contiguous expected.\nRegenerate: cargo test -p v7-text --test arabic_cells selection_candidate -- --ignored\n");
    fs::write(path, provenance).unwrap();
}

/// Owner-approved selection highlight (2026-11-06): logical cells [0,6) of a bidi
/// row, highlighted per mapped visual cell. Pixels must match exactly.
#[test]
fn approved_selection_golden() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let image = render_selection(&mut engine, "ABC ببب XYZ", false, Base::Ltr, Some(0..6));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/bidi-selection.png");
    assert!(
        golden_matches(&path, &image),
        "bidi-selection differs from its approved golden"
    );
}
