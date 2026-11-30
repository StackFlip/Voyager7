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

/// The full variable Cascadia Mono the package step fetches, or the one
/// `V7_VARIABLE_FONT` names; None when neither is there.
fn variable_font() -> Option<Vec<u8>> {
    let path = std::env::var("V7_VARIABLE_FONT").map_or_else(
        |_| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../build/sidecar/fonts/CascadiaMono.ttf")
        },
        std::path::PathBuf::from,
    );
    std::fs::read(path).ok()
}
fn raster(engine: &mut Engine, weight: u16, text: &str) -> Vec<u8> {
    let mut run = GlyphRun::new(8);
    let mut bitmap = Bitmap::new(65536);
    engine.shape(
        text,
        &Attrs::new()
            .family(Family::Name("Cascadia Mono"))
            .weight(v7_text::fontdb::Weight(weight)),
        32.0,
        &mut run,
    );
    engine.rasterize(run.glyphs().first().unwrap(), 32.0, &mut bitmap);
    bitmap.data().to_vec()
}

#[test]
fn font_variation_axes_reach_each_style() {
    let Some(data) = variable_font() else {
        eprintln!("skipped: no variable Cascadia Mono (run cargo xtask package)");
        return;
    };
    let mut engine = Engine::new(&[&data], Limits::default()).unwrap();
    let regular = raster(&mut engine, 400, "H");
    let bold = raster(&mut engine, 700, "H");
    // font-variation = wght=200 thins regular text only.
    engine.set_variations(0, &[(*b"wght", 200.0)]);
    let light = raster(&mut engine, 400, "H");
    assert_ne!(light, regular);
    assert_eq!(raster(&mut engine, 700, "H"), bold);
    // font-variation-bold = wght=500 changes bold text.
    engine.set_variations(1, &[(*b"wght", 500.0)]);
    assert_ne!(raster(&mut engine, 700, "H"), bold);
    // Out of the axis range, or an axis the font lacks: ignored (Ghostty).
    engine.set_variations(0, &[(*b"wght", 5000.0), (*b"ZZZZ", 1.0)]);
    assert_eq!(raster(&mut engine, 400, "H"), regular);
    // Clearing every style returns to cosmic-text's own rasters.
    engine.set_variations(0, &[]);
    engine.set_variations(1, &[]);
    assert_eq!(raster(&mut engine, 400, "H"), regular);
    assert!(engine.variations(0).is_empty());
}
