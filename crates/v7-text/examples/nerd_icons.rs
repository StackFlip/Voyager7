//! Side-by-side Nerd Font icon comparison on the CPU reference compositor: an
//! eza-style `ll` listing and a starship-style prompt, drawn the way Voyager7
//! drew them before (Cascadia Mono NF at its natural size), with Ghostty's
//! constraints on Cascadia Mono NF, and with Ghostty's constraints on Symbols
//! Nerd Font (the font Ghostty embeds).
//!
//! `cargo run -p v7-text --example nerd_icons -- CascadiaMono.ttf CascadiaMonoNF.ttf SymbolsNerdFont-Regular.ttf OUT.png`
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
use std::{env, fs};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::discovery::nerd_font_symbol;
use v7_text::nerd_font::{GridMetrics, constraint_width, render_constraint};
use v7_text::{Attrs, Engine, Family, GlyphRun, Limits};

const BG: [u8; 4] = [0x28, 0x2c, 0x34, 255];
const FG: [u8; 4] = [0xdc, 0xdf, 0xe4, 255];
const BLUE: [u8; 4] = [0x7a, 0xa2, 0xc8, 255];
const YELLOW: [u8; 4] = [0xe5, 0xc0, 0x7b, 255];
const RED: [u8; 4] = [0xe0, 0x6c, 0x75, 255];
const GREEN: [u8; 4] = [0x98, 0xc3, 0x79, 255];
const PURPLE: [u8; 4] = [0xc6, 0x78, 0xdd, 255];
const COLUMNS: u16 = 52;

/// One screen line as (text, colour) segments.
type Line = &'static [(&'static str, [u8; 4])];

const SCREEN: &[Line] = &[
    &[
        ("Voyager7", GREEN),
        (" on ", FG),
        ("\u{e0a0} main", PURPLE),
        (" [$\u{21e1}]", RED),
        (" is ", FG),
        ("\u{f487} v0.0.0", YELLOW),
        (" via ", FG),
        ("\u{e7a8} v1.96.0", RED),
    ],
    &[("\u{03bb} ll", FG)],
    &[
        ("drwxr-xr-x - sal 22 Nov 15:30 ", FG),
        ("\u{e5ff} build", BLUE),
    ],
    &[
        ("drwxr-xr-x - sal 11 Nov 09:40 ", FG),
        ("\u{e5ff} crates", BLUE),
    ],
    &[
        ("drwxr-xr-x - sal 22 Nov 14:53 ", FG),
        ("\u{f07b} docs", BLUE),
    ],
    &[
        ("drwxr-xr-x - sal 21 Nov 19:09 ", FG),
        ("\u{e5fc} scripts", BLUE),
    ],
    &[
        ("drwxr-xr-x - sal 4 Nov 21:50  ", FG),
        ("\u{e5ff} vendor", BLUE),
    ],
    &[
        ("-rw-rw-r-- 13k sal 22 Nov 14:53 ", FG),
        ("\u{e7a8} Cargo.lock", FG),
    ],
    &[
        ("-rw-rw-r-- 1.3k sal 7 Nov 12:28 ", FG),
        ("\u{e7a8} Cargo.toml", YELLOW),
    ],
    &[
        ("-rw-rw-r-- 264 sal 6 Nov 11:32  ", FG),
        ("\u{e6b2} clippy.toml", FG),
    ],
    &[
        ("-rw-rw-r-- 2.1k sal 4 Nov 23:25 ", FG),
        ("\u{f313} flake.lock", FG),
    ],
    &[
        ("-rw-rw-r-- 1.5k sal 5 Nov 23:21 ", FG),
        ("\u{f48a} GLOSSARY.md", FG),
    ],
    &[
        ("-rw-rw-r-- 24k sal 22 Nov 15:27 ", FG),
        ("\u{f00ba} README.md", YELLOW),
    ],
    &[
        ("-rw-rw-r-- 16 sal 6 Nov 11:32   ", FG),
        ("\u{f0ac}\u{f013}\u{f115} rustfmt.toml", FG),
    ],
];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Natural,
    Constrained,
}

fn panel(
    engine: &mut Engine,
    symbols: &str,
    mode: Mode,
    title: &str,
    (grid, metrics): (Grid, &GridMetrics),
) -> Compositor {
    let rows = SCREEN.len() + 2;
    let width = u16::try_from(usize::from(grid.columns) * usize::from(grid.cell_width)).unwrap();
    let height = u16::try_from(rows * usize::from(grid.cell_height)).unwrap();
    let mut page = Compositor::new(width, height);
    let blank = Cell {
        content: Content::Empty,
        fg: FG,
        bg: BG,
    };
    page.render(engine, &vec![blank; usize::from(grid.columns) * rows], grid);
    let mut lines: Vec<Vec<(char, [u8; 4])>> = vec![title.chars().map(|c| (c, GREEN)).collect()];
    lines.push(Vec::new());
    for line in SCREEN {
        lines.push(
            line.iter()
                .flat_map(|(t, c)| t.chars().map(move |ch| (ch, *c)))
                .collect(),
        );
    }
    let mut run = GlyphRun::new(16);
    for (row, cells) in lines.iter().enumerate() {
        for (column, &(ch, colour)) in cells.iter().enumerate() {
            if ch == ' ' || column >= usize::from(grid.columns) {
                continue;
            }
            let text = ch.to_string();
            let family = if nerd_font_symbol(&text) {
                symbols
            } else {
                "Cascadia Mono"
            };
            engine.shape(
                &text,
                &Attrs::new().family(Family::Name(family)),
                grid.size_px,
                &mut run,
            );
            let Some(glyph) = run.glyphs().first().cloned() else {
                continue;
            };
            let anchor = (
                column as i32 * i32::from(grid.cell_width),
                row as i32 * i32::from(grid.cell_height),
            );
            let cp = u32::from(ch);
            // An empty cell past the line's text reads as 0, as in the renderer.
            let at = |i: usize| cells.get(i).map_or(0, |(c, _)| u32::from(*c));
            match render_constraint(cp) {
                Some(c) if mode == Mode::Constrained => {
                    let previous = column.checked_sub(1).map(at);
                    let next = (column + 1 < usize::from(grid.columns)).then(|| at(column + 1));
                    let width = constraint_width(previous, cp, 1, next);
                    page.overlay_constrained(
                        engine,
                        &glyph,
                        anchor,
                        grid,
                        colour,
                        (&c, width, metrics),
                    );
                }
                _ => page.overlay_glyph(engine, &glyph, anchor, grid, colour),
            }
        }
    }
    page
}

fn main() {
    let args: Vec<String> = env::args().collect();
    assert_eq!(
        args.len(),
        5,
        "usage: CASCADIA CASCADIA_NF SYMBOLS_NF OUT.png"
    );
    let fonts: Vec<Vec<u8>> = args[1..4]
        .iter()
        .map(|p| fs::read(p).expect("font"))
        .collect();
    let refs: Vec<&[u8]> = fonts.iter().map(Vec::as_slice).collect();
    let mut engine = Engine::new(&refs, Limits::default()).unwrap();
    // 10 px cells: Cascadia's 1200/2048 em advance at 17.07 px.
    let size = 10.0 * 2048.0 / 1200.0;
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let face = engine.font_metrics(&attrs, size).unwrap();
    let cell_height = (face.ascent + face.descent + face.line_gap).round();
    let top = (face.line_gap / 2.0 + face.ascent).round();
    let metrics = GridMetrics::new(
        face.face(),
        (10, cell_height as u32),
        f64::from(cell_height - top),
    );
    let grid = Grid {
        columns: COLUMNS,
        cell_width: 10,
        cell_height: cell_height as u16,
        origin_x: 0,
        origin_y: 0,
        baseline: top as i32,
        size_px: size,
    };
    let panels = [
        panel(
            &mut engine,
            "Cascadia Mono NF",
            Mode::Natural,
            "Before: Cascadia Mono NF, natural",
            (grid, &metrics),
        ),
        panel(
            &mut engine,
            "Cascadia Mono NF",
            Mode::Constrained,
            "Constraints, Cascadia Mono NF",
            (grid, &metrics),
        ),
        panel(
            &mut engine,
            "Symbols Nerd Font",
            Mode::Constrained,
            "After: Symbols Nerd Font+constraints",
            (grid, &metrics),
        ),
    ];
    let gap = 12_usize;
    let panel_width = usize::from(panels[0].width());
    let height = usize::from(panels[0].height());
    let width = panels.len() * panel_width + (panels.len() - 1) * gap;
    let mut rgba = vec![0x10_u8; width * height * 4];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel[3] = 255;
    }
    for (i, page) in panels.iter().enumerate() {
        let x0 = i * (panel_width + gap);
        for y in 0..height {
            let source = &page.rgba()[y * panel_width * 4..(y + 1) * panel_width * 4];
            let start = (y * width + x0) * 4;
            rgba[start..start + panel_width * 4].copy_from_slice(source);
        }
    }
    let file = fs::File::create(&args[4]).expect("output");
    let mut encoder = png::Encoder::new(file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba)
        .unwrap();
    println!(
        "{}: {width}x{height} px, cell 10x{cell_height}, size {size:.3} px",
        args[4]
    );
}
