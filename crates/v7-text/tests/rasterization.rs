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
