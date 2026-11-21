use v7_text::{Attrs, Bitmap, BitmapFormat, Engine, Family, GlyphRun, Limits};

#[test]
fn latin_coverage_placement_determinism_and_empty_space() {
    let mut engine = Engine::new(&[include_bytes!("fonts/Latin.ttf")], Limits::default()).unwrap();
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(4096);
    engine.shape(
        "H ",
        &Attrs::new().family(Family::Name("Noto Sans")),
        16.0,
        &mut run,
    );
    engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    assert_eq!(bitmap.format(), BitmapFormat::Alpha);
    assert!(bitmap.width() > 0 && bitmap.width() <= 16);
    assert!(bitmap.height() > 0 && bitmap.height() <= 24);
    assert!(bitmap.left().abs() <= 4);
    assert!(bitmap.top() > 0 && bitmap.top() <= 20);
    assert_eq!(
        bitmap.data().len(),
        (bitmap.width() * bitmap.height()) as usize
    );
    assert!(bitmap.data().iter().any(|byte| *byte > 0));
    let first = bitmap.data().to_vec();
    let placement = (bitmap.left(), bitmap.top(), bitmap.width(), bitmap.height());
    engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    assert_eq!(bitmap.data(), first);
    assert_eq!(
        (bitmap.left(), bitmap.top(), bitmap.width(), bitmap.height()),
        placement
    );
    engine.rasterize(&run.glyphs()[1], 16.0, &mut bitmap);
    assert!(bitmap.data().is_empty());
    assert_eq!(bitmap.width() * bitmap.height(), 0);
}

#[test]
fn raster_hinting_switch_is_keyed_even_for_existing_glyphs() {
    use v7_text::RasterHinting;
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(4096);
    engine.shape(
        "م",
        &Attrs::new().family(v7_text::Family::Name("Cascadia Mono")),
        20.48,
        &mut run,
    );
    assert_eq!(engine.raster_hinting(), RasterHinting::Enabled);
    engine.rasterize(&run.glyphs()[0], 20.48, &mut bitmap);
    let hinted = bitmap.data().to_vec();
    engine.set_raster_hinting(RasterHinting::Disabled);
    engine.rasterize(&run.glyphs()[0], 20.48, &mut bitmap);
    assert_ne!(bitmap.data(), hinted);
    engine.set_raster_hinting(RasterHinting::Enabled);
    engine.rasterize(&run.glyphs()[0], 20.48, &mut bitmap);
    assert_eq!(bitmap.data(), hinted);
}

#[test]
fn antialias_switch_is_keyed_even_for_existing_glyphs() {
    use v7_text::RasterAntialias;
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(4096);
    engine.shape(
        "aم",
        &Attrs::new().family(Family::Name("Cascadia Mono")),
        20.48,
        &mut run,
    );
    assert_eq!(engine.raster_antialias(), RasterAntialias::Enabled);
    for glyph in run.glyphs() {
        engine.rasterize(glyph, 20.48, &mut bitmap);
        let smooth = bitmap.data().to_vec();
        let placement = (bitmap.left(), bitmap.top(), bitmap.width(), bitmap.height());
        assert!(smooth.iter().any(|v| *v != 0 && *v != 255));
        engine.set_raster_antialias(RasterAntialias::Disabled);
        engine.rasterize(glyph, 20.48, &mut bitmap);
        let aliased = bitmap.data().to_vec();
        assert_eq!(bitmap.format(), BitmapFormat::Alpha);
        assert_eq!(
            (bitmap.left(), bitmap.top(), bitmap.width(), bitmap.height()),
            placement
        );
        assert!(aliased.iter().all(|v| *v == 0 || *v == 255));
        // Every fully covered pixel stays lit; nothing appears outside the ink.
        for (a, s) in aliased.iter().zip(&smooth) {
            assert!(*s < 255 || *a == 255);
            assert!(*s > 0 || *a == 0);
        }
        // The anti-aliased cache entry is untouched by the aliased copy.
        engine.set_raster_antialias(RasterAntialias::Enabled);
        engine.rasterize(glyph, 20.48, &mut bitmap);
        assert_eq!(bitmap.data(), smooth);
    }
}

#[test]
fn antialias_off_keeps_colour_bitmaps() {
    let mut engine = Engine::new(
        &[include_bytes!("golden-fixtures/CosmicTestEmoji.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    engine.shape(
        "\u{26a1}\u{fe0f}",
        &Attrs::new().family(Family::Name("CosmicTestEmoji")),
        19.2,
        &mut run,
    );
    let glyph = &run.glyphs()[0];
    engine.rasterize(glyph, 19.2, &mut bitmap);
    assert_eq!(bitmap.format(), BitmapFormat::Rgba);
    let colour = bitmap.data().to_vec();
    engine.set_raster_antialias(v7_text::RasterAntialias::Disabled);
    engine.rasterize(glyph, 19.2, &mut bitmap);
    assert_eq!(bitmap.format(), BitmapFormat::Rgba);
    assert_eq!(bitmap.data(), colour);
}
