use std::sync::Arc;
use v7_text::discovery::{Face, Index, candidates, platform_families};
use v7_text::{Attrs, Engine, GlyphRun, Limits};

#[test]
fn policy_orders_and_cache_rejects_stale_or_corrupt_data() {
    let face = |family: &str, sidecar| Face {
        family: family.into(),
        path: format!("{family}.ttf"),
        index: 0,
        style: 0,
        coverage: [u64::MAX; 4],
        sidecar,
    };
    let index = Index {
        signature: 42,
        faces: vec![
            face("Side", true),
            face("Other", false),
            face("Segoe UI Emoji", false),
            face("User", false),
            face("Consolas", false),
        ],
    };
    let names: Vec<_> = candidates(&index, "😀", "Consolas", &["User"])
        .into_iter()
        .map(|i| index.faces.get(i).unwrap().family.as_str())
        .collect();
    assert_eq!(
        names,
        ["Consolas", "User", "Segoe UI Emoji", "Other", "Side"]
    );
    let bytes = index.serialize();
    assert_eq!(Index::parse(&bytes, 42), Some(index));
    assert!(Index::parse(&bytes, 43).is_none());
    assert!(Index::parse(&bytes[..bytes.len() - 1], 42).is_none());
    assert_eq!(
        platform_families("日本語").first(),
        Some(&"Microsoft YaHei")
    );
}

#[test]
fn reconfiguration_adds_faces_and_reports_missing_clusters() {
    let mut engine = Engine::new(&[include_bytes!("fonts/Latin.ttf")], Limits::default()).unwrap();
    let mut run = GlyphRun::new(64);
    engine.shape("😀", &Attrs::new(), 16.0, &mut run);
    assert!(!run.missing_clusters().is_empty());
    let data: Arc<dyn AsRef<[u8]> + Send + Sync> =
        Arc::new(include_bytes!("golden-fixtures/CosmicTestEmoji.ttf").to_vec());
    engine.add_font(data).unwrap();
    engine.shape("😀", &Attrs::new(), 16.0, &mut run);
    assert!(run.missing_clusters().is_empty());
    assert!(engine.add_font(Arc::new(vec![0_u8; 4])).is_err());
    engine.shape("😀", &Attrs::new(), 16.0, &mut run);
    assert!(run.missing_clusters().is_empty());
}

#[test]
fn whole_graphemes_and_caps_survive_reconfiguration() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/Latin.ttf")],
        Limits {
            font_count: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(
        engine.add_font(Arc::new(include_bytes!("fonts/Arabic.ttf").to_vec())),
        Err(v7_text::FontError::FontLimit)
    );
    let mut run = GlyphRun::new(64);
    engine.shape("A\u{301}", &Attrs::new(), 16.0, &mut run);
    assert_eq!(run.missing_clusters().len(), 1);
    assert_eq!(run.missing_clusters().first(), Some(&(0..3)));
    engine.shape("Hello", &Attrs::new(), 16.0, &mut run);
    assert!(run.missing_clusters().is_empty());
    let faces =
        v7_text::discovery::inspect(include_bytes!("fonts/Arabic.ttf"), "Arabic.ttf", false);
    assert!(
        faces
            .iter()
            .any(|f| f.family == "Noto Sans Arabic" && f.may_cover("ب"))
    );
    assert!(!v7_text::discovery::supports(
        include_bytes!("fonts/Latin.ttf"),
        0,
        "A\u{301}"
    ));
}

#[test]
fn shared_primary_can_shape_and_rasterize() {
    let mut engine = Engine::from_shared(
        Arc::new(include_bytes!("fonts/Latin.ttf").to_vec()),
        Limits::default(),
    )
    .unwrap();
    let mut run = GlyphRun::new(64);
    engine.shape("Hello", &Attrs::new(), 16.0, &mut run);
    let mut bitmap = v7_text::Bitmap::new(65536);
    engine.rasterize(run.glyphs().first().unwrap(), 16.0, &mut bitmap);
    assert!(bitmap.data().iter().any(|b| *b != 0));
}

#[test]
fn configured_sidecar_precedes_consolas_and_user_fallbacks() {
    let index = Index {
        signature: 0,
        faces: [
            ("Other sidecar", true),
            ("User", false),
            ("Consolas", false),
            ("Cascadia Mono", true),
            ("Other installed", false),
            ("Cascadia Mono", false),
        ]
        .into_iter()
        .map(|(family, sidecar)| Face {
            family: family.into(),
            path: family.into(),
            index: 0,
            style: 400,
            coverage: [u64::MAX; 4],
            sidecar,
        })
        .collect(),
    };
    assert_eq!(
        candidates(&index, "A", "Cascadia Mono", &["User"]),
        [3, 5, 2, 1, 4, 0]
    );
    assert_eq!(
        candidates(&index, "A", "Missing", &["User"]),
        [2, 1, 4, 5, 0, 3]
    );
}
