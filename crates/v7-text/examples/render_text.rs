//! Render a UTF-8 text file the way Voyager7 shows it after `cat`: each line is
//! wrapped at the terminal width by cells (as terminal autowrap does), and every
//! row is laid out with implicit bidi (ADR 0006) on the CPU reference compositor.
//!
//! `cargo run -p v7-text --example render_text -- FONT.ttf INPUT.txt COLUMNS OUT.png`
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::expect_used)]
use std::{env, fs};
#[path = "support/page.rs"]
mod page;
use v7_text::compose::Grid;
use v7_text::{Attrs, Engine, Family, Limits};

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
    let mut engine = Engine::new(&[&font], Limits::default()).unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let (page, missing) = page::render(&mut engine, &attrs, &text, grid);
    let width = u32::from(page.width());
    let height = u32::from(page.height());
    let file = fs::File::create(&args[4]).expect("output");
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(page.rgba())
        .unwrap();
    println!(
        "{}: {columns} columns, {width}x{height} px, {missing} missing glyphs",
        args[4]
    );
}
