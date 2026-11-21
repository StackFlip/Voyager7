//! `v7-font-antialias = false`: aliased glyph and sprite coverage.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::{Attrs, Bitmap, Engine, Family, GlyphRun, Limits, RasterAntialias};

const FG: [u8; 4] = [230, 230, 230, 255];
const BG: [u8; 4] = [20, 24, 30, 255];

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

fn grid(columns: u16) -> Grid {
    Grid {
        columns,
        cell_width: 12,
        cell_height: 32,
        origin_x: 0,
        origin_y: 0,
        baseline: 24,
        size_px: 19.2,
    }
}

/// Box drawing and Powerline sprites (diagonals, arcs, triangles), then the
/// approved `latin-arabic` text run, as in `compose_goldens::latin_arabic_line`.
fn scene(engine: &mut Engine, sprites: bool) -> Compositor {
    let row = "┌─╭╮╱╲╳░▒▓\u{e0b0}\u{e0b2}\u{e0b1}│";
    let mut cells: Vec<_> = (0..32)
        .map(|_| Cell {
            content: Content::Empty,
            fg: FG,
            bg: BG,
        })
        .collect();
    if sprites {
        for (cell, ch) in cells.iter_mut().zip(row.chars()) {
            cell.content = Content::Sprite(ch);
        }
    }
    let mut image = Compositor::new(384, 32);
    image.render(engine, &cells, grid(32));
    if !sprites {
        let mut run = GlyphRun::new(128);
        engine.shape(
            "Hello ABC لا السلام عليكم",
            &Attrs::new().family(Family::Name("Noto Sans")),
            19.2,
            &mut run,
        );
        for glyph in run.glyphs() {
            image.overlay_glyph(engine, glyph, (0, 0), grid(32), FG);
        }
    }
    image
}

fn colours(image: &Compositor) -> (usize, usize, usize) {
    let mut counts = (0, 0, 0);
    for pixel in image.rgba().chunks_exact(4) {
        if pixel == FG {
            counts.0 += 1;
        } else if pixel == BG {
            counts.1 += 1;
        } else {
            counts.2 += 1;
        }
    }
    counts
}

#[test]
fn aliased_scenes_use_only_foreground_and_background() {
    for sprites in [false, true] {
        let mut engine = engine();
        let smooth = colours(&scene(&mut engine, sprites));
        assert!(smooth.2 > 0, "anti-aliased scene has edge colours");
        engine.set_raster_antialias(RasterAntialias::Disabled);
        let aliased = colours(&scene(&mut engine, sprites));
        assert_eq!(aliased.2, 0, "sprites={sprites}: {aliased:?}");
        assert!(aliased.0 > 0);
    }
}

#[test]
fn default_and_restored_scenes_match_the_approved_golden() {
    let golden = decode(include_bytes!("golden/latin-arabic.png"));
    let mut engine = engine();
    assert_eq!(engine.raster_antialias(), RasterAntialias::Enabled);
    assert_eq!(scene(&mut engine, false).rgba(), golden);
    // Toggling must not leave aliased or stale bitmaps behind.
    engine.set_raster_antialias(RasterAntialias::Disabled);
    let aliased = scene(&mut engine, false);
    assert_ne!(aliased.rgba(), golden);
    engine.set_raster_antialias(RasterAntialias::Enabled);
    assert_eq!(scene(&mut engine, false).rgba(), golden);
    engine.set_raster_antialias(RasterAntialias::Disabled);
    assert_eq!(scene(&mut engine, false).rgba(), aliased.rgba());
}

#[test]
fn no_glyph_vanishes_at_small_sizes() {
    let text = "!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~ ء آ أ ؤ إ ئ ا ب ة ت ث ج ح خ د ذ ر ز س ش ص ض ط ظ ع غ ف ق ك ل م ن ه و ى ي ً ٌ ٍ َ ُ ِ ّ ْ";
    let mut engine = engine();
    let mut run = GlyphRun::new(512);
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    for size in [8.0, 9.0, 10.0, 12.0, 13.0] {
        for family in ["Noto Sans", "Noto Sans Arabic"] {
            engine.shape(
                text,
                &Attrs::new().family(Family::Name(family)),
                size,
                &mut run,
            );
            for glyph in run.glyphs() {
                engine.set_raster_antialias(RasterAntialias::Enabled);
                engine.rasterize(glyph, size, &mut bitmap);
                // Ink a reader can see: some pixel at least a fifth covered.
                if !bitmap.data().iter().any(|v| *v >= 51) {
                    continue;
                }
                engine.set_raster_antialias(RasterAntialias::Disabled);
                engine.rasterize(glyph, size, &mut bitmap);
                assert!(
                    bitmap.data().contains(&255),
                    "{family} {size}px glyph {} vanished",
                    glyph.glyph_id()
                );
            }
        }
    }
}

fn decode(bytes: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    data.truncate(info.buffer_size());
    data
}
