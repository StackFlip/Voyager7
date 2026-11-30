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

#[test]
fn configured_simple_matches_advanced() {
    for (font, family) in [
        (
            include_bytes!("fonts/CascadiaMono-Latin.ttf").as_slice(),
            "Cascadia Mono",
        ),
        (
            include_bytes!("fonts/NotoSans-Latin.ttf").as_slice(),
            "Noto Sans",
        ),
    ] {
        let mut engine = Engine::new(&[font], Limits::default()).unwrap();
        let attrs = Attrs::new().family(Family::Name(family));
        let mut expected = GlyphRun::new(128);
        let mut actual = GlyphRun::new(128);
        for text in [
            "Hello 123 files.txt",
            "Àéñü ÿ",
            "AV fi ffi -> !=",
            "0123456789",
        ] {
            engine.disable_simple_text();
            engine.shape(text, &attrs, 20.48, &mut expected);
            engine.configure_simple_text(&attrs, 20.48);
            if family == "Cascadia Mono" || text == "0123456789" {
                assert!(
                    engine.simple_text_eligible(text, &attrs, 20.48),
                    "{family} {text}"
                );
            }
            engine.shape(text, &attrs, 20.48, &mut actual);
            assert_eq!(actual.glyphs().len(), expected.glyphs().len());
            for (a, b) in actual.glyphs().iter().zip(expected.glyphs()) {
                assert_eq!(a.glyph_id(), b.glyph_id());
                assert_eq!(a.cluster(), b.cluster());
                assert!((a.x() - b.x()).abs() < 0.001, "{family} {text}");
                assert!((a.advance() - b.advance()).abs() < 0.001);
                assert_eq!(a.offset(), b.offset());
            }
        }
    }
}

#[test]
fn simple_configuration_and_custom_features_fall_back() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono-Latin.ttf")],
        Limits::default(),
    )
    .unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    engine.configure_simple_text(&attrs, 16.0);
    assert!(engine.simple_text_eligible("Hello", &attrs, 16.0));
    assert!(!engine.simple_text_eligible("Hello", &attrs, 17.0));
    let mut custom = attrs.clone();
    custom.font_features.features.push(cosmic_text::Feature {
        tag: cosmic_text::FeatureTag::new(b"liga"),
        value: 1,
    });
    assert!(!engine.simple_text_eligible("Hello", &custom, 16.0));
    engine.configure_simple_text(&custom, 16.0);
    assert!(!engine.simple_text_eligible("Hello", &custom, 16.0));
    engine.configure_simple_text(&attrs, 16.0);
    engine.set_monospace_family("Cascadia Mono");
    assert!(!engine.simple_text_eligible("Hello", &attrs, 16.0));
}
