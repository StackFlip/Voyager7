use v7_text::{Attrs, Direction, Engine, Family, GlyphRun, Limits};

const LATIN: &[u8] = include_bytes!("fonts/Latin.ttf");
const ARABIC: &[u8] = include_bytes!("fonts/Arabic.ttf");

fn engine() -> Result<Engine, v7_text::FontError> {
    Engine::new(&[LATIN, ARABIC], Limits::default())
}

#[test]
fn latin_clusters_and_hmtx_advances() {
    let mut engine = engine().unwrap();
    let mut run = GlyphRun::new(64);
    engine.shape(
        "Hello",
        &Attrs::new().family(Family::Name("Noto Sans")),
        16.0,
        &mut run,
    );
    assert_eq!(run.glyphs().len(), 5);
    // Fixture hmtx, 1000 units/em; independent of cosmic-text.
    let widths = [741.0, 564.0, 258.0, 258.0, 605.0];
    for (i, (glyph, width)) in run.glyphs().iter().zip(widths).enumerate() {
        assert_eq!(
            glyph.cluster(),
            u32::try_from(i).unwrap()..u32::try_from(i + 1).unwrap()
        );
        assert_eq!(glyph.direction(), Direction::LeftToRight);
        assert!((glyph.advance() - width * 16.0 / 1000.0).abs() < 0.001);
    }
}

#[test]
fn arabic_lam_alef_is_one_rtl_cluster() {
    let mut engine = engine().unwrap();
    let mut run = GlyphRun::new(64);
    engine.shape(
        "لا",
        &Attrs::new().family(Family::Name("Noto Sans Arabic")),
        16.0,
        &mut run,
    );
    assert_eq!(run.glyphs().len(), 1);
    let glyph = &run.glyphs()[0];
    assert_eq!(glyph.direction(), Direction::RightToLeft);
    assert_eq!(glyph.cluster(), 0..4);
    assert_eq!(glyph.glyph_id(), 55); // HarfBuzz 14.5.1: [55=0+582].
}

#[test]
fn arabic_contextual_forms() {
    let mut engine = engine().unwrap();
    let mut run = GlyphRun::new(64);
    engine.shape(
        "بب",
        &Attrs::new().family(Family::Name("Noto Sans Arabic")),
        16.0,
        &mut run,
    );
    let ids: Vec<_> = run.glyphs().iter().map(v7_text::Glyph::glyph_id).collect();
    assert_eq!(ids, [18, 19]); // HarfBuzz 14.5.1, visual order.
    assert!(
        run.glyphs()
            .iter()
            .all(|g| g.direction() == Direction::RightToLeft)
    );
}

#[test]
fn mixed_bidi_visual_order() {
    let mut engine = engine().unwrap();
    let mut run = GlyphRun::new(64);
    engine.shape(
        "AB بب C",
        &Attrs::new().family(Family::Name("Noto Sans")),
        16.0,
        &mut run,
    );
    let clusters: Vec<_> = run.glyphs().iter().map(|g| g.cluster().start).collect();
    assert_eq!(clusters, [0, 1, 2, 5, 3, 7, 8]);
    assert_eq!(run.glyphs()[3].direction(), Direction::RightToLeft);
    assert_eq!(run.glyphs()[4].direction(), Direction::RightToLeft);
    assert!(run.glyphs().windows(2).all(|g| g[0].x() <= g[1].x()));
}
