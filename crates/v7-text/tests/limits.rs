use v7_text::{Attrs, Bitmap, Engine, FontError, GlyphRun, Limits};

const FONT: &[u8] = include_bytes!("fonts/Latin.ttf");

#[test]
fn font_errors_are_recoverable() {
    assert!(matches!(
        Engine::new(&[], Limits::default()),
        Err(FontError::InvalidFont)
    ));
    assert!(matches!(
        Engine::new(&[b"not a font"], Limits::default()),
        Err(FontError::InvalidFont)
    ));
    let limits = Limits {
        font_count: 1,
        ..Limits::default()
    };
    assert!(matches!(
        Engine::new(&[FONT, FONT], limits),
        Err(FontError::FontLimit)
    ));
    let limits = Limits {
        font_bytes: 1,
        ..Limits::default()
    };
    assert!(matches!(
        Engine::new(&[FONT], limits),
        Err(FontError::ByteLimit)
    ));
}

#[test]
fn empty_line_clears_previous_output() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let mut run = GlyphRun::new(16);
    engine.shape("Hello", &Attrs::new(), 16.0, &mut run);
    assert_eq!(run.glyphs().len(), 5);
    engine.shape("", &Attrs::new(), 16.0, &mut run);
    assert!(run.glyphs().is_empty());
}

#[test]
#[should_panic(expected = "text.len()")]
fn text_cap_is_asserted() {
    let mut engine = Engine::new(
        &[FONT],
        Limits {
            text_bytes: 4,
            ..Limits::default()
        },
    )
    .unwrap();
    engine.shape("Hello", &Attrs::new(), 16.0, &mut GlyphRun::new(16));
}

#[test]
#[should_panic(expected = "out.glyphs.len()")]
fn glyph_cap_is_asserted() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    engine.shape("Hello", &Attrs::new(), 16.0, &mut GlyphRun::new(1));
}

#[test]
#[should_panic(expected = "image.data.len()")]
fn bitmap_cap_is_asserted() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    let mut run = GlyphRun::new(16);
    engine.shape("H", &Attrs::new(), 16.0, &mut run);
    engine.rasterize(&run.glyphs()[0], 16.0, &mut Bitmap::new(1));
}

#[test]
#[should_panic(expected = "size_px.is_finite()")]
fn nonfinite_size_is_asserted() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    engine.shape("H", &Attrs::new(), f32::NAN, &mut GlyphRun::new(16));
}

#[test]
#[should_panic(expected = "text.contains")]
fn multiple_paragraphs_are_rejected() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    engine.shape("Hello\nHello", &Attrs::new(), 16.0, &mut GlyphRun::new(16));
}

#[test]
fn raster_cache_eviction_preserves_output() {
    let limits = Limits {
        raster_entries: 1,
        ..Limits::default()
    };
    let mut engine = Engine::new(&[FONT], limits).unwrap();
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(4096);
    engine.shape("He", &Attrs::new(), 16.0, &mut run);
    engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    let first = bitmap.data().to_vec();
    engine.rasterize(&run.glyphs()[1], 16.0, &mut bitmap);
    engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    assert_eq!(bitmap.data(), first);
}

#[test]
#[should_panic(expected = "text.contains")]
fn unicode_bidi_paragraph_separator_is_rejected() {
    let mut engine = Engine::new(&[FONT], Limits::default()).unwrap();
    engine.shape("A\u{001c}ا", &Attrs::new(), 16.0, &mut GlyphRun::new(16));
}
