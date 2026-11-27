//! Constrained rasterization: Cascadia Mono sets the grid (12 px cells at
//! 20.48 px) and the Symbols Nerd Font subset supplies the icons, as Ghostty's
//! embedded symbols font does.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use v7_text::nerd_font::{GridMetrics, constraint};
use v7_text::{Attrs, Bitmap, Engine, Family, Glyph, GlyphRun, Limits};

const CASCADIA: &[u8] = include_bytes!("fonts/CascadiaMono-Latin.ttf");
const SYMBOLS: &[u8] = include_bytes!("fonts/SymbolsNerdFont-Subset.ttf");
const SIZE: f32 = 20.48;
const FOLDER: char = '\u{f07b}';

fn setup() -> (Engine, GridMetrics) {
    let mut engine = Engine::new(&[CASCADIA, SYMBOLS], Limits::default()).unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let face = engine.font_metrics(&attrs, SIZE).unwrap();
    assert!(face.cap_height > 0.0);
    let width = face.advance.round() as u32;
    let height = (face.ascent + face.descent + face.line_gap).round() as u32;
    let top = (face.line_gap / 2.0 + face.ascent).round();
    let metrics = GridMetrics::new(
        face.face(),
        (width, height),
        f64::from(height) - f64::from(top),
    );
    (engine, metrics)
}

fn glyph(engine: &mut Engine, text: char) -> Glyph {
    let mut run = GlyphRun::new(8);
    let attrs = Attrs::new().family(Family::Name("Symbols Nerd Font"));
    engine.shape(&text.to_string(), &attrs, SIZE, &mut run);
    let glyph = run.glyphs()[0].clone();
    assert_ne!(glyph.glyph_id(), 0, "{text:?} missing from the fixture");
    glyph
}

/// Inked extent of `bitmap` relative to the pen origin, y down from the
/// baseline: (left, right, top, bottom), exclusive ends.
fn ink(bitmap: &Bitmap) -> (i32, i32, i32, i32) {
    let (w, h) = (bitmap.width() as usize, bitmap.height() as usize);
    let mut cols = (i32::MAX, i32::MIN);
    let mut rows = (i32::MAX, i32::MIN);
    for y in 0..h {
        for x in 0..w {
            if bitmap.data()[y * w + x] > 64 {
                cols = (cols.0.min(x as i32), cols.1.max(x as i32 + 1));
                rows = (rows.0.min(y as i32), rows.1.max(y as i32 + 1));
            }
        }
    }
    assert!(cols.0 < cols.1, "no ink");
    (
        bitmap.left() + cols.0,
        bitmap.left() + cols.1,
        rows.0 - bitmap.top(),
        rows.1 - bitmap.top(),
    )
}

fn constrained(engine: &mut Engine, m: &GridMetrics, icon: char, width: u8) -> Bitmap {
    let g = glyph(engine, icon);
    let c = constraint(u32::from(icon)).unwrap();
    let mut out = Bitmap::new(256 * 256 * 4);
    assert!(engine.rasterize_constrained(&g, SIZE, (c, width), m, &mut out));
    out
}

#[test]
fn grid_is_twelve_by_twenty_four() {
    let (_, m) = setup();
    assert_eq!(
        (m.cell_width, m.cell_height, m.face_width),
        (12.0, 24.0, 12.0)
    );
}

#[test]
fn a_wide_icon_shrinks_into_one_cell_when_crowded() {
    let (mut engine, m) = setup();
    let (left, right, top, bottom) = ink(&constrained(&mut engine, &m, FOLDER, 1));
    let baseline = m.cell_height - m.cell_baseline;
    assert!(left >= 0, "{left}");
    // y runs down from the baseline: the cell spans -baseline..cell_baseline.
    assert!(f64::from(right) <= m.cell_width, "{right}");
    assert!(right - left >= 11, "{left}..{right}");
    assert!(f64::from(top) >= -baseline && f64::from(bottom) <= m.cell_baseline);
}

#[test]
fn a_wide_icon_keeps_its_size_with_a_free_cell() {
    let (mut engine, m) = setup();
    let (left, right, top, bottom) = ink(&constrained(&mut engine, &m, FOLDER, 2));
    // Natural size: 1890 x 1654 font units of 2048 at 20.48 px.
    assert!((left..right).len().abs_diff(19) <= 1, "{left}..{right}");
    assert!((top..bottom).len().abs_diff(17) <= 1, "{top}..{bottom}");
    // Left-aligned (Center1 with a group wider than one cell), inside two cells.
    assert_eq!(left, 0);
    assert!(f64::from(right) <= 2.0 * m.cell_width);
    // Vertically centred on the face box.
    let face_bottom = m.cell_baseline - m.face_y;
    let face_top = face_bottom - m.face_height;
    let middle = f64::from(top + bottom) / 2.0;
    assert!(
        (middle - f64::midpoint(face_top, face_bottom)).abs() <= 1.0,
        "{middle}"
    );
}

#[test]
fn icons_draw_larger_than_their_crowded_form() {
    let (mut engine, m) = setup();
    for icon in ['\u{f115}', '\u{f0001}', '\u{e725}', '\u{f0ac}'] {
        let (l1, r1, ..) = ink(&constrained(&mut engine, &m, icon, 1));
        let (l2, r2, ..) = ink(&constrained(&mut engine, &m, icon, 2));
        assert!(r2 - l2 >= r1 - l1, "{icon:?}");
        assert!(f64::from(r1) <= m.cell_width + 0.5, "{icon:?}");
    }
}

#[test]
fn constrained_raster_ignores_hinting() {
    let (mut engine, m) = setup();
    let a = constrained(&mut engine, &m, FOLDER, 2);
    engine.set_raster_hinting(v7_text::RasterHinting::Disabled);
    let b = constrained(&mut engine, &m, FOLDER, 2);
    assert_eq!(a.data(), b.data());
    assert_eq!(
        (a.left(), a.top(), a.width(), a.height()),
        (b.left(), b.top(), b.width(), b.height())
    );
}

#[test]
fn a_blank_outline_draws_nothing() {
    let (mut engine, m) = setup();
    let space = glyph(&mut engine, ' ');
    let c = constraint(u32::from(FOLDER)).unwrap();
    let mut out = Bitmap::new(256 * 256 * 4);
    assert!(engine.rasterize_constrained(&space, SIZE, (c, 1), &m, &mut out));
    assert_eq!((out.width(), out.height()), (0, 0));
}

/// Columns of a 3-cell compositor row that hold any foreground ink.
fn inked_columns(engine: &mut Engine, m: &GridMetrics, next: char) -> [bool; 3] {
    use v7_text::compose::{Cell, Compositor, Content, Grid};
    use v7_text::nerd_font::{constraint_width, render_constraint};
    let grid = Grid {
        columns: 3,
        cell_width: 12,
        cell_height: 24,
        origin_x: 0,
        origin_y: 0,
        baseline: (m.cell_height - m.cell_baseline) as i32,
        size_px: SIZE,
    };
    let black = [0, 0, 0, 255];
    let empty = Cell {
        content: Content::Empty,
        fg: [255; 4],
        bg: black,
    };
    let mut page = Compositor::new(36, 24);
    page.render(engine, &[empty; 3], grid);
    let icon = glyph(engine, FOLDER);
    let width = constraint_width(None, u32::from(FOLDER), 1, Some(u32::from(next)));
    let c = render_constraint(u32::from(FOLDER)).unwrap();
    page.overlay_constrained(engine, &icon, (0, 0), grid, [255; 4], (&c, width, m));
    let mut columns = [false; 3];
    for (i, pixel) in page.rgba().chunks_exact(4).enumerate() {
        if pixel[0] > 64 {
            columns[i % 36 / 12] = true;
        }
    }
    columns
}

#[test]
fn compositor_lets_an_icon_spill_into_a_following_space_only() {
    let (mut engine, m) = setup();
    assert_eq!(inked_columns(&mut engine, &m, ' '), [true, true, false]);
    assert_eq!(inked_columns(&mut engine, &m, 'z'), [true, false, false]);
}

/// An eza-style listing and a prompt with the fixture icons, drawn the way the
/// renderer draws them: Cascadia Mono text, constrained Symbols Nerd Font icons.
fn candidate_scene(engine: &mut Engine, m: &GridMetrics) -> v7_text::compose::Compositor {
    use v7_text::compose::{Cell, Compositor, Content, Grid};
    use v7_text::nerd_font::{constraint_width, render_constraint};
    const LINES: [&str; 6] = [
        "Voyager7 on \u{e0a0} main via \u{e7a8} v1.96",
        "\u{e5ff} build  \u{f07b} docs  \u{f115} open",
        "\u{f0001} adobe  \u{e725} branch  \u{f0ac} web",
        "\u{f013}\u{f013} pair  \u{e7a8}z crowded",
        "edge                           \u{f07b}",
        "",
    ];
    let columns = 32_u16;
    let grid = Grid {
        columns,
        cell_width: 12,
        cell_height: 24,
        origin_x: 0,
        origin_y: 0,
        baseline: (m.cell_height - m.cell_baseline) as i32,
        size_px: SIZE,
    };
    let blank = Cell {
        content: Content::Empty,
        fg: [230, 230, 230, 255],
        bg: [20, 24, 30, 255],
    };
    let mut page = Compositor::new(columns * 12, 24 * LINES.len() as u16);
    page.render(
        engine,
        &vec![blank; usize::from(columns) * LINES.len()],
        grid,
    );
    let mut run = GlyphRun::new(8);
    for (row, line) in LINES.iter().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let at = |i: usize| chars.get(i).map_or(0, |c| u32::from(*c));
        for (column, &ch) in chars.iter().enumerate() {
            if ch == ' ' {
                continue;
            }
            let cp = u32::from(ch);
            let family = if render_constraint(cp).is_some() {
                "Symbols Nerd Font"
            } else {
                "Cascadia Mono"
            };
            engine.shape(
                &ch.to_string(),
                &Attrs::new().family(Family::Name(family)),
                SIZE,
                &mut run,
            );
            let glyph = run.glyphs()[0].clone();
            let anchor = (column as i32 * 12, row as i32 * 24);
            let fg = [230, 230, 230, 255];
            if let Some(c) = render_constraint(cp) {
                let next = (column + 1 < usize::from(columns)).then(|| at(column + 1));
                let width = constraint_width(column.checked_sub(1).map(at), cp, 1, next);
                page.overlay_constrained(engine, &glyph, anchor, grid, fg, (&c, width, m));
            } else {
                page.overlay_glyph(engine, &glyph, anchor, grid, fg);
            }
        }
    }
    page
}

/// Approved by the owner on 2026-11-27; on a mismatch the new image is in
/// target/golden-candidates/ for review.
#[test]
fn nerd_icons_candidate() {
    use std::{fs, path::PathBuf};
    let (mut engine, m) = setup();
    let page = candidate_scene(&mut engine, &m);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let approved = root.join("tests/golden/nerd-icons.png");
    let matches = fs::read(&approved).ok().is_some_and(|data| {
        let mut reader = png::Decoder::new(std::io::Cursor::new(data))
            .read_info()
            .unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        bytes[..info.buffer_size()] == *page.rgba()
    });
    if matches {
        return;
    }
    let directory = root.join("../../target/golden-candidates");
    fs::create_dir_all(&directory).unwrap();
    let file = fs::File::create(directory.join("nerd-icons.png")).unwrap();
    let mut encoder = png::Encoder::new(file, u32::from(page.width()), u32::from(page.height()));
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(page.rgba())
        .unwrap();
    fs::write(
        directory.join("nerd-icons.txt"),
        format!(
            "Input: prompt with U+E0A0/U+E7A8; folders U+E5FF/U+F07B/U+F115 before spaces; \
             U+F0001, U+E725, U+F0AC; U+F013 U+F013 adjacent (one cell each); U+E7A8 before z \
             (one cell); U+F07B in the last column (one cell)\n\
             Cell: 12x24 px; size: 20.48 px; Cascadia Mono text, Symbols Nerd Font icons under \
             Ghostty's Nerd Font constraints (v7_text::nerd_font)\n\
             Backend: CPU reference, v7-text + cosmic-text 0.19.0/swash outlines + zeno; icons unhinted\n\
             OS: {}\nScale: 1.0; straight RGBA8, encoded sRGB source-over\n\
             Fonts: tests/fonts/CascadiaMono-Latin.ttf, SHA256 \
             9bf590fd65a3ddc9415187a0815d1273f9ccf7b8d58e39cbeb535aa33ce83f37\n \
             tests/fonts/SymbolsNerdFont-Subset.ttf, SHA256 \
             6534ca2b9078a1a85d59ec1b8f95d56a93574e99a87fc52cb1c0e64250899339\n\
             Approval: APPROVED by the owner on 2026-11-27 (viewed zoomed); pixels must match exactly.\n",
            std::env::consts::OS
        ),
    )
    .unwrap();
    panic!("nerd-icons differs from tests/golden; review target/golden-candidates/nerd-icons.png");
}
