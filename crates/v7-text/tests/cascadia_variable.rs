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
