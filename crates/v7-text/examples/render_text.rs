//! Render a UTF-8 text file the way Voyager7 shows it after `cat`: each line is
//! wrapped at the terminal width by cells (as terminal autowrap does), and every
//! row is laid out with implicit bidi (ADR 0006) on the CPU reference compositor.
//!
//! `cargo run -p v7-text --example render_text -- FONT.ttf INPUT.txt COLUMNS OUT.png`
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::expect_used)]
use std::{env, fs};
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{Cell as LogicalCell, RowLayout};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::{Attrs, Engine, Family, Limits};

const FG: [u8; 4] = [230, 230, 230, 255];
const BG: [u8; 4] = [20, 24, 30, 255];

fn main() {
    let args: Vec<String> = env::args().collect();
    assert_eq!(args.len(), 5, "usage: FONT INPUT COLUMNS OUT.png");
    let font = fs::read(&args[1]).expect("font");
    let text = fs::read_to_string(&args[2]).expect("input");
    let columns: u16 = args[3].parse().expect("columns");
    let grid = Grid {
        columns,
        cell_width: 12,
        cell_height: 32,
        origin_x: 0,
        origin_y: 0,
        baseline: 24,
        size_px: 20.48,
    };
    let rows = wrap(&text, usize::from(columns));
    let width = usize::from(columns) * 12;
    let mut engine = Engine::new(&[&font], Limits::default()).unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let mut row_image = Compositor::new(u16::try_from(width).unwrap(), 32);
    let mut layout = RowLayout::new(columns, 4096, 1024);
    let blank = vec![
        Cell {
            content: Content::Empty,
            fg: FG,
            bg: BG
        };
        usize::from(columns)
    ];
    let mut pixels = Vec::with_capacity(width * 32 * 4 * rows.len());
    let (mut missing, mut rtl_rows) = (0, 0);
    for row in &rows {
        row_image.render(&mut engine, &blank, grid);
        if !row.is_empty() {
            let cells: Vec<_> = row
                .iter()
                .map(|text| LogicalCell { text, width: 1 })
                .collect();
            layout.resolve(
                &cells,
                v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
            );
            rtl_rows += usize::from(v7_text::bidi::contains_rtl(&row.concat()));
            layout.shape(&mut engine, &attrs, grid.size_px, grid.cell_width);
            for anchored in layout.glyphs() {
                missing += usize::from(anchored.glyph.glyph_id() == 0);
                let x = i32::from(anchored.visual_column) * 12;
                row_image.overlay_glyph(&mut engine, &anchored.glyph, (x, 0), grid, FG);
            }
        }
        pixels.extend_from_slice(row_image.rgba());
    }
    let file = fs::File::create(&args[4]).expect("output");
    let height = u32::try_from(rows.len() * 32).unwrap();
    let mut encoder = png::Encoder::new(file, u32::try_from(width).unwrap(), height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    println!(
        "{}: {} rows x {columns} columns ({rtl_rows} with RTL), {width}x{height} px, {missing} missing glyphs",
        args[4],
        rows.len()
    );
}

// Terminal autowrap: break each line every `columns` grapheme cells, mid-word.
fn wrap(text: &str, columns: usize) -> Vec<Vec<&str>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.graphemes(true).collect();
        if cells.is_empty() {
            rows.push(Vec::new());
        }
        for chunk in cells.chunks(columns) {
            rows.push(chunk.to_vec());
        }
    }
    rows
}
