//! Shared fallback faces are mapped by the caller, not copied, so large ones
//! loaded first must not starve a later fallback. On Windows the colour emoji
//! sidecar (`NotoColorEmoji.ttf`, about 10.7 MiB) and `msyh.ttc` (15-19 MiB)
//! filled the 32 MiB byte cap, and Hangul, Nerd Font symbols and sextants drew
//! as boxes for the rest of the session.
use std::sync::Arc;
use v7_text::{Attrs, Engine, Family, FontError, GlyphRun, Limits};

const CASCADIA: &[u8] = include_bytes!("fonts/CascadiaMono-Latin.ttf");
const EMOJI: &[u8] = include_bytes!("golden-fixtures/CosmicTestEmoji.ttf");
const CJK: &[u8] = include_bytes!("fonts/CJK.otf");
const SYMBOLS: &[u8] = include_bytes!("fonts/SymbolsNerdFont-Subset.ttf");
const MIB: usize = 1024 * 1024;

/// A real face followed by zero padding up to the size of the Windows file it
/// stands in for, the way the application passes a mapping of the whole file.
/// Sizes are the bundled `CascadiaMono.ttf`, `NotoColorEmoji.ttf` and
/// `SymbolsNerdFont-Regular.ttf`, and Windows 10's `msyh.ttc`.
fn shared(font: &[u8], bytes: usize) -> Arc<dyn AsRef<[u8]> + Send + Sync> {
    let mut data = font.to_vec();
    data.resize(bytes.max(font.len()), 0);
    Arc::new(data)
}

fn shape(engine: &mut Engine, text: &str) -> GlyphRun {
    let mut run = GlyphRun::new(16);
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    engine.shape(text, &attrs, 16.0, &mut run);
    run
}

#[test]
fn late_fallback_resolves_after_large_shared_faces() {
    let mut engine = Engine::from_shared(shared(CASCADIA, 714_804), Limits::default()).unwrap();
    // The bad order: colour emoji and CJK first, as a page with both shows them.
    engine.add_font(shared(EMOJI, 10_673_480)).unwrap();
    engine.add_font(shared(CJK, 19 * MIB)).unwrap();
    engine
        .set_cluster_family("\u{4e16}", "Noto Sans CJK SC")
        .unwrap();
    assert!(shape(&mut engine, "\u{4e16}").missing_clusters().is_empty());
    // Then a small fallback that is needed later.
    engine.add_font(shared(SYMBOLS, 2_440_316)).unwrap();
    engine
        .set_cluster_family("\u{f07b}", "Symbols Nerd Font")
        .unwrap();
    let run = shape(&mut engine, "\u{f07b}");
    assert!(run.missing_clusters().is_empty());
    assert_eq!(engine.face_name(&run.glyphs()[0]), "SymbolsNF");
}

#[test]
fn shared_faces_need_no_byte_budget_but_copies_do() {
    let tight = Limits {
        font_bytes: 1,
        ..Limits::default()
    };
    let mut engine = Engine::from_shared(shared(CASCADIA, 0), tight).unwrap();
    engine.add_font(shared(SYMBOLS, 0)).unwrap();
    assert!(matches!(
        Engine::new(&[CASCADIA], tight),
        Err(FontError::ByteLimit)
    ));
    // The face count still bounds what a shared source can add.
    let one = Limits {
        font_count: 1,
        ..Limits::default()
    };
    let mut engine = Engine::from_shared(shared(CASCADIA, 0), one).unwrap();
    assert_eq!(
        engine.add_font(shared(SYMBOLS, 0)),
        Err(FontError::FontLimit)
    );
}

/// A budget rebuild replaces the Engine; the new one must draw as the old one
/// did (`font-variation*`, `font-style* = false`, hinting, nostalgia).
#[test]
fn rebuilt_engine_keeps_every_font_policy() {
    let strike = Arc::new(
        v7_text::nostalgia::BitmapFont::from_file(include_bytes!("../data/anakron-8x12.v7bf.z"))
            .unwrap(),
    );
    let mut old = Engine::from_shared(shared(CASCADIA, 0), Limits::default()).unwrap();
    old.set_raster_hinting(v7_text::RasterHinting::Disabled);
    old.set_bitmap_font(Some(strike.clone()));
    old.set_variations(0, &[(*b"wght", 350.0)]);
    old.set_variations(3, &[(*b"slnt", -5.0)]);
    old.set_style_off(1, true);
    let mut next = Engine::from_shared(shared(CASCADIA, 0), Limits::default()).unwrap();
    next.copy_policies_from(&old);
    assert_eq!(next.raster_hinting(), v7_text::RasterHinting::Disabled);
    assert!(Arc::ptr_eq(&next.bitmap_font_shared().unwrap(), &strike));
    for style in 0..4 {
        assert_eq!(next.variations(style), old.variations(style));
    }
    let bold = Attrs::new()
        .family(Family::Name("Cascadia Mono"))
        .weight(v7_text::fontdb::Weight::BOLD);
    let mut run = GlyphRun::new(16);
    next.shape("H", &bold, 16.0, &mut run);
    assert_eq!(run.glyphs()[0].weight(), 400, "bold stays turned off");
    // Copying clears what the old Engine no longer sets.
    old.set_variations(0, &[]);
    old.set_variations(3, &[]);
    old.set_style_off(1, false);
    old.set_bitmap_font(None);
    next.copy_policies_from(&old);
    assert!((0..4).all(|style| next.variations(style).is_empty()));
    assert!(next.bitmap_font_shared().is_none());
    next.shape("H", &bold, 16.0, &mut run);
    assert_eq!(run.glyphs()[0].weight(), 700);
}
