#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_text::compose::{Cell, Compositor, Content, Grid, Presentation, requested_presentation};
use v7_text::{Engine, Limits};
fn engine() -> Engine {
    Engine::new(&[include_bytes!("fonts/Latin.ttf")], Limits::default()).unwrap()
}
fn grid() -> Grid {
    Grid {
        columns: 2,
        cell_width: 8,
        cell_height: 16,
        origin_x: 0,
        origin_y: 0,
        baseline: 12,
        size_px: 12.0,
    }
}
#[test]
fn straight_alpha_source_over_and_clipped_origin() {
    let mut image = Compositor::new(16, 16);
    let cells = [
        Cell {
            content: Content::Sprite('█'),
            fg: [255, 0, 0, 128],
            bg: [0, 0, 255, 255],
        },
        Cell {
            content: Content::Empty,
            fg: [0; 4],
            bg: [0, 255, 0, 128],
        },
    ];
    image.render(&mut engine(), &cells, grid());
    assert_eq!(&image.rgba()[..4], &[128, 0, 127, 255]);
    assert_eq!(&image.rgba()[32..36], &[0, 255, 0, 128]);
    let mut shifted = grid();
    shifted.origin_x = -4;
    shifted.origin_y = -8;
    image.render(&mut engine(), &cells, shifted);
    assert_eq!(&image.rgba()[..4], &[128, 0, 127, 255]);
    assert_eq!(&image.rgba()[16..20], &[0, 255, 0, 128]);
    assert_eq!(&image.rgba()[15 * 16 * 4..15 * 16 * 4 + 4], &[0; 4]);
}
#[test]
fn powerline_between_contrasting_backgrounds_is_visible_and_seamless() {
    let mut image = Compositor::new(16, 16);
    let cells = [
        Cell {
            content: Content::Empty,
            fg: [0; 4],
            bg: [255, 0, 0, 255],
        },
        Cell {
            content: Content::Sprite('\u{e0b0}'),
            fg: [255, 0, 0, 255],
            bg: [0, 0, 255, 255],
        },
    ];
    image.render(&mut engine(), &cells, grid());
    for row in image.rgba().chunks_exact(64) {
        assert_eq!(&row[28..36], &[255, 0, 0, 255, 255, 0, 0, 255]);
    }
    assert_eq!(&image.rgba()[60..64], &[0, 0, 255, 255]);
}
#[test]
fn lightning_selectors_report_the_requested_presentation() {
    assert_eq!(requested_presentation("⚡"), Presentation::Default);
    assert_eq!(requested_presentation("⚡\u{fe0e}"), Presentation::Text);
    assert_eq!(requested_presentation("⚡\u{fe0f}"), Presentation::Emoji);
}

#[test]
fn color_lightning_preserves_artwork_when_foreground_changes() {
    use v7_text::{Attrs, Bitmap, BitmapFormat, Family, GlyphRun};
    let mut engine = Engine::new(
        &[include_bytes!("golden-fixtures/CosmicTestEmoji.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut run = GlyphRun::new(8);
    engine.shape(
        "⚡\u{fe0f}",
        &Attrs::new().family(Family::Name("CosmicTestEmoji")),
        20.0,
        &mut run,
    );
    assert_eq!(run.glyphs().len(), 1);
    let glyph = &run.glyphs()[0];
    assert_ne!(glyph.glyph_id(), 0);
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    engine.rasterize(glyph, 20.0, &mut bitmap);
    assert_eq!(bitmap.format(), BitmapFormat::Rgba);
    assert!(
        bitmap
            .data()
            .chunks_exact(4)
            .any(|p| p[3] > 0 && p[0] != p[2])
    );
    let geometry = Grid {
        size_px: 20.0,
        baseline: 24,
        cell_width: 32,
        cell_height: 32,
        columns: 1,
        ..grid()
    };
    let mut image = Compositor::new(32, 32);
    let mut cells = [Cell {
        content: Content::Glyph(glyph),
        fg: [255, 0, 0, 255],
        bg: [0, 0, 0, 255],
    }];
    image.render(&mut engine, &cells, geometry);
    let red = image.rgba().to_vec();
    cells[0].fg = [0, 255, 0, 255];
    image.render(&mut engine, &cells, geometry);
    assert_eq!(image.rgba(), red);
    assert!(red.chunks_exact(4).any(|p| p[0] > 0));
}
