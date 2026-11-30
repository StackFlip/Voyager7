#![allow(clippy::unwrap_used)]
use v7_text::{Attrs, Engine, Family, GlyphRun, Limits, fontdb};

#[test]
fn a_disabled_style_shapes_as_regular() {
    let data = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fonts/Latin.ttf"
    ))
    .unwrap();
    let mut engine = Engine::new(&[&data], Limits::default()).unwrap();
    let bold = Attrs::new()
        .family(Family::Monospace)
        .weight(fontdb::Weight::BOLD);
    let mut run = GlyphRun::new(8);
    engine.shape("H", &bold, 16.0, &mut run);
    let weight = |run: &GlyphRun| run.glyphs().first().unwrap().weight();
    assert_eq!(weight(&run), 700);
    // font-style-bold = false: bold text draws in the regular style.
    engine.set_style_off(1, true);
    engine.shape("H", &bold, 16.0, &mut run);
    assert_eq!(weight(&run), 400);
    // Regular can never be turned off.
    engine.set_style_off(0, true);
    engine.set_style_off(1, false);
    engine.shape("H", &bold, 16.0, &mut run);
    assert_eq!(weight(&run), 700);
}
