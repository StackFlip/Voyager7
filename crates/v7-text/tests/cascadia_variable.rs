#![allow(clippy::unwrap_used)]
use v7_text::{Attrs, Bitmap, Engine, Family, GlyphRun, Limits};

#[test]
#[ignore = "requires cargo xtask sidecar font; diagnostic probe"]
fn variable_weight_axis_changes_raster() {
    let data = std::fs::read("../../build/sidecar/fonts/CascadiaMono.ttf").unwrap();
    let mut engine = Engine::new(&[&data], Limits::default()).unwrap();
    let mut run = GlyphRun::new(8);
    let mut bitmap = Bitmap::new(65536);
    let mut rasters = Vec::new();
    for weight in [400, 700] {
        engine.shape(
            "H",
            &Attrs::new()
                .family(Family::Name("Cascadia Mono"))
                .weight(v7_text::fontdb::Weight(weight)),
            32.0,
            &mut run,
        );
        engine.rasterize(run.glyphs().first().unwrap(), 32.0, &mut bitmap);
        rasters.push(bitmap.data().to_vec());
    }
    assert_ne!(rasters.first(), rasters.get(1), "swash must apply wght");
}

#[test]
#[ignore = "requires cached full Cascadia Mono variable font"]
fn variable_simple_ascii_uses_direct_path() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../build/cascadia-probe/CascadiaMono.ttf");
    let bytes = std::fs::read(path).unwrap();
    let mut engine = v7_text::Engine::new(&[&bytes], v7_text::Limits::default()).unwrap();
    let attrs = v7_text::Attrs::new().family(v7_text::Family::Name("Cascadia Mono"));
    let text = "11/06/2026  12:34 PM    <DIR>          Voyager7 files.txt";
    let mut reference = v7_text::GlyphRun::new(128);
    let mut actual = v7_text::GlyphRun::new(128);
    engine.shape(text, &attrs, 20.48, &mut reference);
    engine.configure_simple_text(&attrs, 20.48);
    assert!(engine.simple_text_eligible(text, &attrs, 20.48));
    engine.shape(text, &attrs, 20.48, &mut actual);
    for (a, b) in reference.glyphs().iter().zip(actual.glyphs()) {
        assert_eq!(a.glyph_id(), b.glyph_id());
        assert!((a.x() - b.x()).abs() < 0.001);
    }
}
