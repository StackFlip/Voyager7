//! `v7-nostalgia` reference images: ANAKRON at 1x, 2x and 3x, with the
//! fallback chain for scripts it lacks. CPU compositor, like the other goldens.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::{fs, path::PathBuf, sync::Arc};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::nostalgia::BitmapFont;
use v7_text::{Engine, Limits};

const FG: [u8; 4] = [230, 230, 230, 255];
const BG: [u8; 4] = [20, 24, 30, 255];

/// ANAKRON from the sidecar file the packager ships, read from the repo.
fn anakron() -> BitmapFont {
    let file = fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/anakron-8x12.v7bf.z"
    ))
    .unwrap();
    BitmapFont::from_file(&file).unwrap()
}

fn write_png(path: &std::path::Path, image: &Compositor) {
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, u32::from(image.width()), u32::from(image.height()));
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(image.rgba())
        .unwrap();
}

fn candidates() -> PathBuf {
    let directory =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/golden-candidates");
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn grid(columns: u16, scale: u16) -> Grid {
    Grid {
        columns,
        cell_width: 8 * scale,
        cell_height: 12 * scale,
        origin_x: 0,
        origin_y: 0,
        baseline: 10 * i32::from(scale),
        size_px: 10.0 * f32::from(scale),
    }
}

/// Which source draws the sprite range: rows alternate ANAKRON's own glyphs and
/// Voyager7's sprites on the 8x12 base grid, for the owner and the ADR.
#[test]
#[ignore = "writes a comparison sheet for review"]
fn box_sources_sheet() {
    let lines = [
        "╭─┬─╮┌──┐ ┏━┳━┓ ╔═╦═╗ ░░▒▒▓▓██ \u{e0b0}\u{e0b1}\u{e0b2}\u{e0b3}",
        "│ │ │├──┤ ┃ ┃ ┃ ║ ║ ║ ░░▒▒▓▓██ ▀▄▌▐▖▗▘▝",
        "├─┼─┤└──┘ ┣━╋━┫ ╠═╬═╣ ╱╲╳ ╴╵╶╷ ▁▂▃▅▆▇",
        "╰─┴─╯╞╡╟╢ ┗━┻━┛ ╚═╩═╝ ┄┅┆┇┈┉┊┋ ╌╍╎╏",
    ];
    let font = anakron();
    for scale in [1, 3] {
        let mut cells = Vec::new();
        for sprites in [false, true] {
            for line in lines.iter().chain(&[""]) {
                for ch in line.chars().chain(std::iter::repeat(' ')).take(40) {
                    let content = if ch == ' ' {
                        Content::Empty
                    } else if sprites {
                        Content::Sprite(ch)
                    } else if font.contains(ch) {
                        Content::Bitmap(ch)
                    } else {
                        Content::Empty
                    };
                    cells.push(Cell {
                        content,
                        fg: FG,
                        bg: if sprites { [30, 34, 44, 255] } else { BG },
                    });
                }
            }
        }
        let mut engine = Engine::new(
            &[include_bytes!("fonts/CascadiaMono.ttf")],
            Limits::default(),
        )
        .unwrap();
        engine.set_bitmap_font(Some(Arc::new(anakron())));
        let mut image = Compositor::new(40 * 8 * scale, 10 * 12 * scale);
        image.render(&mut engine, &cells, grid(40, scale));
        write_png(
            &candidates().join(format!("nostalgia-box-sources-x{scale}.png")),
            &image,
        );
    }
    let missing: Vec<_> = (0x2500..=0x259f_u32)
        .chain(0xe0b0..=0xe0b3)
        .filter_map(char::from_u32)
        .filter(|c| !font.contains(*c))
        .collect();
    eprintln!(
        "ANAKRON lacks {} of 164 sprite characters: {missing:?}",
        missing.len()
    );
}

/// Prompt, sprite-range glyphs, Arabic, brackets in RTL, CJK, emoji and a
/// symbol ANAKRON lacks, through the renderer's nostalgia steps.
const LINE: &str = "C:\\Users\\sal> ╭─╮░▒▓\u{e0b0} الكرامة (1) 世界 \u{26a1} ✓ é";
const COLUMNS: u16 = 48;

struct Line {
    image: Compositor,
    /// Visual column ranges of the scripts the bitmap font lacks.
    arabic: std::ops::Range<u16>,
    cjk: std::ops::Range<u16>,
    emoji: u16,
}

fn fixture_engine() -> Engine {
    let mut engine = Engine::new(
        &[
            include_bytes!("fonts/CascadiaMono.ttf"),
            include_bytes!("fonts/CJK.otf"),
            include_bytes!("golden-fixtures/CosmicTestEmoji.ttf"),
        ],
        Limits::default(),
    )
    .unwrap();
    engine.set_bitmap_font(Some(Arc::new(anakron())));
    engine
}

/// Grow `range` (empty while `None`) to cover `columns`.
fn cover(range: &mut Option<std::ops::Range<u16>>, columns: std::ops::Range<u16>) {
    let merged = range.clone().map_or(columns.clone(), |r| {
        r.start.min(columns.start)..r.end.max(columns.end)
    });
    *range = Some(merged);
}

fn mixed_line(scale: u16) -> Line {
    use unicode_segmentation::UnicodeSegmentation;
    use v7_text::bidi::{Base, Cell as Logical, Context, Mode, RowLayout};
    use v7_text::nostalgia::{CellSource, PixelGrid};
    let mut engine = fixture_engine();
    let attrs = v7_text::Attrs::new().family(v7_text::Family::Name("Cascadia Mono"));
    let size = engine.nostalgia_size(&attrs).unwrap() * f32::from(scale);
    let logical: Vec<Logical<'_>> = LINE
        .graphemes(true)
        .map(|text| Logical {
            text,
            width: if "世界".contains(text) { 2 } else { 1 },
        })
        .collect();
    let mut row = RowLayout::new(COLUMNS, 4096, 512);
    row.resolve(&logical, Mode::Implicit(Base::Ltr), Context::default());
    row.shape(&mut engine, &attrs, size, 8 * scale);
    let font = anakron();
    let mut cells: Vec<Cell<'_>> = (0..COLUMNS)
        .map(|_| Cell {
            content: Content::Empty,
            fg: FG,
            bg: BG,
        })
        .collect();
    // Logical column -> (text, source), as the renderer decides per cell.
    let mut sources = std::collections::BTreeMap::new();
    let (mut arabic, mut cjk, mut emoji) = (None, None, 0);
    let mut column = 0_usize;
    for cell in &logical {
        let visual = row.logical_to_visual()[column];
        let rtl = row.directions()[column] == v7_text::Direction::RightToLeft;
        let source = font.cell_source(cell.text, true, rtl);
        cells[usize::from(visual)].content = match source {
            CellSource::Bitmap(c) => Content::Bitmap(c),
            CellSource::Sprite(c) => Content::Sprite(c),
            CellSource::Text => Content::Empty,
        };
        if v7_text::nostalgia::device_grid(cell.text) {
            cover(&mut arabic, visual..visual + 1);
        }
        if cell.width == 2 {
            cover(&mut cjk, visual..visual + 2);
        }
        if cell.text == "\u{26a1}" {
            emoji = visual;
        }
        sources.insert(column, (cell.text, source));
        column += usize::from(cell.width);
    }
    let grid = Grid {
        size_px: size,
        ..grid(COLUMNS, scale)
    };
    let mut image = Compositor::new(COLUMNS * 8 * scale, 12 * scale);
    image.render(&mut engine, &cells, grid);
    for anchored in row.glyphs() {
        let (text, source) = sources[&usize::from(anchored.logical_column)];
        if source == CellSource::Text {
            let policy = PixelGrid::for_cluster(&font, scale, text);
            let anchor = (i32::from(anchored.visual_column) * 8 * i32::from(scale), 0);
            image.overlay_glyph_grid(&mut engine, &anchored.glyph, anchor, grid, FG, policy);
        }
    }
    Line {
        image,
        arabic: arabic.unwrap(),
        cjk: cjk.unwrap(),
        emoji,
    }
}

fn record(scale: u16) -> String {
    format!(
        "Input UTF-8: {LINE}\n\
         Cell: {w}x{h} px (ANAKRON 8x12 x{scale}); baseline {b} px; fallback shaped at {scale} x the size where Cascadia Mono's ascent+descent spans 12 px\n\
         Bitmap: ANAKRON (data/anakron-8x12.v7bf.z) for every character it has, box drawing/shades/Powerline included; mirrored brackets in RTL\n\
         Fallback: Cascadia Mono subset (Latin+Arabic), Noto Sans CJK SC subset (CJK, check mark), CosmicTestEmoji; thresholded and widened 1 px (Arabic: not widened) on the 8x12 grid then x{scale}; Arabic at device resolution from x2, widened to the stem weight\n\
         FG: e6e6e6ff; BG: 14181eff\n\
         Backend: CPU reference, v7-text + cosmic-text 0.19.0/swash; layout hinting disabled; raster hinting enabled\n\
         OS: {}\n\
         Approval: APPROVED by the owner on 2026-11-27 (viewed zoomed); pixels must match exactly.\n",
        std::env::consts::OS,
        w = 8 * scale,
        h = 12 * scale,
        b = 10 * scale,
    )
}

/// Approved by the owner on 2026-11-27; on a mismatch the new images are in
/// target/golden-candidates/ for review.
#[test]
fn mixed_line_candidates() {
    let mut matches = true;
    for scale in 1..=3 {
        let line = mixed_line(scale);
        let name = format!("nostalgia-mixed-x{scale}");
        let approved =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/golden/{name}.png"));
        matches &= fs::read(&approved).is_ok_and(|bytes| decode(&bytes) == line.image.rgba());
        write_png(&candidates().join(format!("{name}.png")), &line.image);
        fs::write(candidates().join(format!("{name}.txt")), record(scale)).unwrap();
    }
    assert!(
        matches,
        "Nostalgia lines differ from tests/golden; review target/golden-candidates/"
    );
}

fn decode(bytes: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    data.truncate(info.buffer_size());
    data
}

fn pixel(image: &Compositor, x: usize, y: usize) -> [u8; 4] {
    let at = (y * usize::from(image.width()) + x) * 4;
    image.rgba()[at..at + 4].try_into().unwrap()
}

/// Whether every scale x scale block in visual columns `columns` is one colour.
fn blocky(line: &Line, columns: std::ops::Range<u16>, scale: u16) -> bool {
    let (k, cell) = (usize::from(scale), 8 * usize::from(scale));
    (usize::from(columns.start) * cell..usize::from(columns.end) * cell).all(|x| {
        (0..12 * k).all(|y| pixel(&line.image, x, y) == pixel(&line.image, x - x % k, y - y % k))
    })
}

#[test]
fn mixed_line_is_two_colour_on_whole_logical_pixels() {
    for scale in 1..=3 {
        let line = mixed_line(scale);
        let cell = 8 * usize::from(scale);
        let emoji = usize::from(line.emoji) * cell..usize::from(line.emoji + 2) * cell;
        for x in 0..usize::from(line.image.width()) {
            for y in 0..12 * usize::from(scale) {
                let p = pixel(&line.image, x, y);
                assert!(
                    emoji.contains(&x) || p == FG || p == BG,
                    "x{scale}: {p:?} at {x},{y}"
                );
            }
        }
        assert!(line.arabic.start < line.arabic.end && line.cjk.start < line.cjk.end);
        // Bitmap glyphs, sprites and CJK sit on the logical grid at every scale.
        assert!(blocky(&line, 0..line.arabic.start, scale));
        assert!(blocky(&line, line.cjk.clone(), scale));
        // Arabic keeps device resolution from x2 on, so it is finer than the grid.
        assert_eq!(
            blocky(&line, line.arabic.clone(), scale),
            scale == 1,
            "x{scale}"
        );
        // CJK ink is present.
        let ink = (usize::from(line.cjk.start) * cell..usize::from(line.cjk.end) * cell)
            .filter(|x| (0..12 * usize::from(scale)).any(|y| pixel(&line.image, *x, y) == FG))
            .count();
        assert!(ink > 4 * usize::from(scale), "x{scale}: CJK ink {ink}");
    }
}

#[test]
fn bitmap_cells_enlarge_exactly() {
    let one = mixed_line(1);
    for scale in 2..=3_usize {
        let line = mixed_line(u16::try_from(scale).unwrap());
        for x in 0..usize::from(one.arabic.start) * 8 {
            for y in 0..12 {
                for (dx, dy) in [(0, 0), (scale - 1, scale - 1)] {
                    assert_eq!(
                        pixel(&line.image, x * scale + dx, y * scale + dy),
                        pixel(&one.image, x, y)
                    );
                }
            }
        }
    }
}
