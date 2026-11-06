#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::{fs, path::PathBuf};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::{Attrs, Engine, Family, GlyphRun, Limits};

fn engine() -> Engine {
    Engine::new(
        &[
            include_bytes!("fonts/Latin.ttf"),
            include_bytes!("fonts/Arabic.ttf"),
        ],
        Limits::default(),
    )
    .unwrap()
}
fn grid(width: u16, height: u16, columns: u16) -> Grid {
    Grid {
        columns,
        cell_width: width,
        cell_height: height,
        origin_x: 0,
        origin_y: 0,
        baseline: i32::from(height) * 3 / 4,
        size_px: f32::from(height) * 0.6,
    }
}
fn cell(character: char) -> Cell<'static> {
    Cell {
        content: Content::Sprite(character),
        fg: [230, 230, 230, 255],
        bg: [20, 24, 30, 255],
    }
}
fn compare(name: &str, image: &Compositor, record: &str) -> bool {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let approved = root.join("tests/golden").join(format!("{name}.png"));
    if approved_matches(&approved, image) {
        return true;
    }
    let directory = root.join("../../target/golden-candidates");
    fs::create_dir_all(&directory).unwrap();
    let candidate = directory.join(format!("{name}.png"));
    let file = fs::File::create(&candidate).unwrap();
    let mut encoder = png::Encoder::new(file, u32::from(image.width()), u32::from(image.height()));
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(image.rgba())
        .unwrap();
    fs::write(directory.join(format!("{name}.txt")),format!("{record}\nBackend: CPU reference, v7-text + cosmic-text 0.19.0/swash; hinting disabled\nOS: {}\nScale: 1.0 (dimensions already physical pixels); 96 DPI, pt = px * 0.75\nAlpha: straight RGBA8; blending: encoded sRGB source-over\nFonts: tests/fonts/Latin.ttf, Noto Sans Regular 2.004, SHA256 ba6f0632d0e319de970737c1a381dc4bc53122cc6c3a83105686dbb8e1290c4f\n tests/fonts/Arabic.ttf, Noto Sans Arabic Regular 2.005, SHA256 c8f632f7f984d82b9a0ffa681efd1f7281921e1e2e74af28d8e616890ed7b993\nApproval: PENDING; never auto-copy into tests/golden\n",std::env::consts::OS)).unwrap();
    eprintln!(
        "Missing/different approved golden; review {}",
        candidate.display()
    );
    false
}

#[test]
#[ignore = "CPU candidate PNGs require owner approval before becoming goldens"]
fn all_sprite_sheets() {
    let mut matches = true;
    for (width, height) in [(6, 12), (9, 17), (24, 48)] {
        let mut cells = Vec::new();
        for cp in (0x2500..=0x259f).chain(0xe0b0..=0xe0b3) {
            cells.push(cell(char::from_u32(cp).unwrap()));
        }
        let mut image = Compositor::new(width * 16, height * 11);
        image.render(&mut engine(), &cells, grid(width, height, 16));
        matches &= compare(
            &format!("sprites-{width}x{height}"),
            &image,
            &format!(
                "Input: U+2500..U+259F then U+E0B0..U+E0B3, row-major, 16 columns\nCell: {width}x{height} px; sprites bypass fonts; light thickness max(1,width/8) px\nFG: e6e6e6ff; BG: 14181eff"
            ),
        );
    }
    assert!(
        matches,
        "Unapproved sprite candidates in target/golden-candidates/"
    );
}

#[test]
#[ignore = "CPU candidate PNG requires owner approval before becoming a golden"]
fn powerline_prompt() {
    let mut cells = vec![cell('█'); 24];
    for (index, item) in cells.iter_mut().enumerate() {
        item.bg = if index < 8 {
            [35, 130, 80, 255]
        } else {
            [30, 45, 90, 255]
        };
        item.fg = if index < 8 {
            [35, 130, 80, 255]
        } else {
            [30, 45, 90, 255]
        };
        if index >= 17 {
            item.bg = [220, 150, 40, 255];
            item.fg = item.bg;
        }
        if index == 8 {
            item.content = Content::Sprite('\u{e0b0}');
            item.fg = [35, 130, 80, 255];
        }
        if index == 16 {
            item.content = Content::Sprite('\u{e0b2}');
            item.fg = [220, 150, 40, 255];
        }
    }
    let mut image = Compositor::new(216, 17);
    let mut engine = engine();
    let geometry = grid(9, 17, 24);
    image.render(&mut engine, &cells, geometry);
    let mut run = GlyphRun::new(32);
    for (text, x) in [("Hello", 4), ("ABC", 90), ("xyz", 162)] {
        engine.shape(
            text,
            &Attrs::new().family(Family::Name("Noto Sans")),
            geometry.size_px,
            &mut run,
        );
        for glyph in run.glyphs() {
            image.overlay_glyph(&mut engine, glyph, (x, 0), geometry, [255, 255, 255, 255]);
        }
    }
    assert!(
        compare(
            "powerline-prompt",
            &image,
            "Input: 24 cells; U+E0B0 at col 8, U+E0B2 at col 16; other cells U+2588; labels Hello at x4, ABC at x90, xyz at x162\nCell: 9x17 px; size: 10.2 px (7.65 pt); text Noto Sans 10.2px (7.65pt), baseline 12px\nColors: green 238250ff, blue 1e2d5aff, gold dc9628ff"
        ),
        "Review target/golden-candidates/powerline-prompt.png"
    );
}

#[test]
#[ignore = "CPU candidate PNG requires owner approval before becoming a golden"]
fn box_table() {
    let text = "┌────┬────┐│    │    │├────┼────┤│    │    │└────┴────┘";
    let cells: Vec<_> = text
        .chars()
        .map(|ch| {
            if ch == ' ' {
                Cell {
                    content: Content::Empty,
                    ..cell('█')
                }
            } else {
                cell(ch)
            }
        })
        .collect();
    let mut image = Compositor::new(99, 85);
    image.render(&mut engine(), &cells, grid(9, 17, 11));
    assert!(
        compare(
            "box-table",
            &image,
            &format!(
                "Input UTF-8: {text:?}, row-major 11 columns\nCell: 9x17 px; sprites bypass fonts\nFG: e6e6e6ff; BG: 14181eff"
            )
        ),
        "Review target/golden-candidates/box-table.png"
    );
}

#[test]
#[ignore = "CPU candidate PNG requires owner approval before becoming a golden"]
fn latin_arabic_line() {
    let mut engine = engine();
    let mut image = Compositor::new(384, 32);
    let geometry = grid(12, 32, 32);
    let cells = vec![
        Cell {
            content: Content::Empty,
            ..cell('█')
        };
        32
    ];
    image.render(&mut engine, &cells, geometry);
    let mut run = GlyphRun::new(128);
    engine.shape(
        "Hello ABC لا السلام عليكم",
        &Attrs::new().family(Family::Name("Noto Sans")),
        19.2,
        &mut run,
    );
    for glyph in run.glyphs() {
        image.overlay_glyph(&mut engine, glyph, (0, 0), geometry, [230, 230, 230, 255]);
    }
    assert!(image.rgba().chunks_exact(4).any(|p| p[0] > 20));
    assert!(
        compare(
            "latin-arabic",
            &image,
            "Input UTF-8: Hello ABC لا السلام عليكم\nCell: 12x32 px; text: 19.2 px (14.4 pt), baseline 24px; primary Noto Sans, Arabic fixture fallback\nFG: e6e6e6ff; BG: 14181eff"
        ),
        "Review target/golden-candidates/latin-arabic.png"
    );
}

#[test]
#[ignore = "CPU candidate PNG requires owner approval before becoming a golden"]
fn color_lightning() {
    let mut engine = Engine::new(
        &[include_bytes!("golden-fixtures/CosmicTestEmoji.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut image = Compositor::new(96, 32);
    let geometry = grid(32, 32, 3);
    let cells = vec![
        Cell {
            content: Content::Empty,
            ..cell('█')
        };
        3
    ];
    image.render(&mut engine, &cells, geometry);
    let mut run = GlyphRun::new(8);
    for (index, text) in ["⚡", "⚡\u{fe0e}", "⚡\u{fe0f}"].iter().enumerate() {
        engine.shape(
            text,
            &Attrs::new().family(Family::Name("CosmicTestEmoji")),
            19.2,
            &mut run,
        );
        for glyph in run.glyphs() {
            image.overlay_glyph(
                &mut engine,
                glyph,
                (i32::try_from(index).unwrap() * 32, 0),
                geometry,
                [255, 0, 255, 255],
            );
        }
    }
    assert!(
        compare(
            "color-lightning",
            &image,
            "Input UTF-8: U+26A1; U+26A1 U+FE0E; U+26A1 U+FE0F, each at successive 32px anchors\nCell: 32x32 px; text: 19.2 px (14.4 pt), baseline 24px\nFont explicitly pinned for all three requests (not a fallback-policy test): tests/golden-fixtures/CosmicTestEmoji.ttf, Noto Color Emoji subset Version 2.047;GOOG;noto-emoji:20240827:6c211821b8442ab3683a502f9a79b2034293fced, SHA256 84a3852735e80ed0bb1b0730a324c883f4afa205b852dfbc35034bc8af659646\nText selector requests are reported separately; this color-only fixture cannot prove text-font fallback.\nFG: ff00ffff (color artwork must not be tinted); BG: 14181eff"
        ),
        "Review target/golden-candidates/color-lightning.png"
    );
}

fn approved_matches(path: &std::path::Path, image: &Compositor) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let Ok(mut reader) = png::Decoder::new(std::io::BufReader::new(file)).read_info() else {
        return false;
    };
    let Some(size) = reader.output_buffer_size() else {
        return false;
    };
    if size != image.rgba().len() {
        return false;
    }
    let mut bytes = vec![0; size];
    let Ok(info) = reader.next_frame(&mut bytes) else {
        return false;
    };
    info.width == u32::from(image.width())
        && info.height == u32::from(image.height())
        && info.color_type == png::ColorType::Rgba
        && info.bit_depth == png::BitDepth::Eight
        && &bytes[..info.buffer_size()] == image.rgba()
}
