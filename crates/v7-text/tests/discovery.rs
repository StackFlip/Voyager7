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

#[test]
fn noto_sidecars_follow_cluster_presentation_without_changing_absent_policy() {
    assert!(!v7_text::discovery::emoji_symbol("1"));
    assert!(v7_text::discovery::emoji_symbol("1️⃣"));
    let mut index = emoji_index();
    for cluster in [
        "😀",
        "⚡",
        "♥\u{fe0f}",
        "👨‍👩‍👧‍👦",
        "🇱🇧",
        "👍🏽",
        "1\u{fe0f}\u{20e3}",
    ] {
        let order = candidates(&index, cluster, "Primary", &["User"]);
        assert_eq!(order, [5, 3, 6, 2, 0, 4, 1], "{cluster}");
    }
    for cluster in ["♥", "♥\u{fe0e}", "⚡\u{fe0e}"] {
        assert_eq!(
            candidates(&index, cluster, "Primary", &["User"]),
            if cluster.contains('\u{fe0e}') {
                [5, 3, 6, 0, 2, 1, 4]
            } else {
                [5, 3, 6, 2, 0, 1, 4]
            }
        );
    }
    assert_eq!(
        candidates(&index, "A", "Primary", &["User"]),
        [5, 3, 6, 2, 0, 1, 4]
    );
    let mut win7 = index.clone();
    win7.faces.retain(|f| f.family != "Segoe UI Emoji");
    let names: Vec<_> = candidates(&win7, "😀", "Primary", &["User"])
        .into_iter()
        .map(|i| win7.faces[i].family.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Primary",
            "Consolas",
            "User",
            "Noto Color Emoji",
            "Segoe UI Symbol",
            "Noto Emoji"
        ]
    );
    index.faces.retain(|f| !f.sidecar);
    for cluster in ["😀", "♥", "♥\u{fe0e}", "♥\u{fe0f}"] {
        let names: Vec<_> = candidates(&index, cluster, "Missing", &["User"])
            .into_iter()
            .map(|i| index.faces[i].family.as_str())
            .collect();
        assert_eq!(
            names,
            if cluster.contains('\u{fe0e}') {
                ["Consolas", "User", "Segoe UI Symbol", "Segoe UI Emoji"]
            } else {
                ["Consolas", "User", "Segoe UI Emoji", "Segoe UI Symbol"]
            }
        );
    }
}

#[test]
#[ignore = "requires cargo xtask sidecar; real upstream fonts, not approved golden fixtures"]
fn real_noto_sidecars_shape_sequences_and_rasterize_color() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/sidecar/fonts");
    let color = std::fs::read(root.join("NotoColorEmoji.ttf")).unwrap();
    let mono = std::fs::read(root.join("NotoEmoji-Regular.ttf")).unwrap();
    let index = Index {
        signature: 0,
        faces: v7_text::discovery::inspect(&color, "NotoColorEmoji.ttf", true),
    };
    for cluster in ["🇱🇧", "👍🏽", "👨‍👩‍👧‍👦"] {
        assert_eq!(candidates(&index, cluster, "Primary", &[]), [0]);
    }
    assert!(v7_text::discovery::supports_emoji(&color, 0, "🇱🇧"));
    assert!(v7_text::discovery::supports_emoji(
        &color,
        0,
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}"
    ));
    newer_fallthrough(&index, &color);
    assert!(!v7_text::discovery::supports_text(&color, 0, "♥︎"));
    assert!(v7_text::discovery::supports_text(&mono, 0, "♥︎"));
    let mut engine = Engine::new(&[&color, &mono], Limits::default()).unwrap();
    let mut run = GlyphRun::new(64);
    let mut bitmap = v7_text::Bitmap::new(256 * 256 * 4);
    let mut colored = false;
    for cluster in [
        "👨‍👩‍👧‍👦",
        "🇱🇧",
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
        "👍🏽",
        "1️⃣",
        "♥️",
        "😀",
    ] {
        engine.shape(
            cluster,
            &Attrs::new().family(v7_text::Family::Name("Noto Color Emoji")),
            15.36,
            &mut run,
        );
        assert!(run.missing_clusters().is_empty(), "{cluster}");
        assert_eq!(run.glyphs().len(), 1, "sequence should ligate: {cluster}");
        engine.rasterize(&run.glyphs()[0], 15.36, &mut bitmap);
        assert_eq!(bitmap.format(), v7_text::BitmapFormat::Rgba, "{cluster}");
        assert!(
            bitmap.data().chunks_exact(4).any(|p| p[3] != 0),
            "{cluster}"
        );
        colored |= bitmap
            .data()
            .chunks_exact(4)
            .any(|p| p[0] != p[1] && p[3] != 0);
    }
    assert!(colored);
    engine.shape(
        "♥︎",
        &Attrs::new().family(v7_text::Family::Name("Noto Emoji")),
        15.36,
        &mut run,
    );
    assert!(run.missing_clusters().is_empty());
    engine.rasterize(&run.glyphs()[0], 15.36, &mut bitmap);
    assert_eq!(bitmap.format(), v7_text::BitmapFormat::Alpha);
    assert!(bitmap.data().iter().any(|&b| b != 0));
}

fn emoji_index() -> Index {
    Index {
        signature: 0,
        faces: [
            ("Segoe UI Symbol", false),
            ("Noto Emoji", true),
            ("Segoe UI Emoji", false),
            ("Consolas", false),
            ("Noto Color Emoji", true),
            ("Primary", true),
            ("User", false),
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
    }
}

#[test]
fn noto_color_precedes_arbitrary_installed_faces_for_emoji_only() {
    let mut index = emoji_index();
    let mut other = index.faces[0].clone();
    other.family = "Other".into();
    index.faces.push(other);
    let names = |cluster: &str| -> Vec<String> {
        candidates(&index, cluster, "Primary", &[])
            .into_iter()
            .map(|i| index.faces[i].family.clone())
            .collect()
    };
    for cluster in ["😀", "🇱🇧"] {
        assert_eq!(
            names(cluster),
            [
                "Primary",
                "Consolas",
                "Segoe UI Emoji",
                "Segoe UI Symbol",
                "Noto Color Emoji",
                "User",
                "Other",
                "Noto Emoji"
            ],
            "{cluster}"
        );
    }
    assert_eq!(
        names("♥\u{fe0e}"),
        [
            "Primary",
            "Consolas",
            "Segoe UI Symbol",
            "Segoe UI Emoji",
            "User",
            "Other",
            "Noto Emoji",
            "Noto Color Emoji"
        ]
    );
}

#[test]
fn sequence_coverage_rejects_split_glyphs() {
    let color = include_bytes!("golden-fixtures/CosmicTestEmoji.ttf");
    assert!(v7_text::discovery::supports_emoji(color, 0, "😀"));
    assert!(!v7_text::discovery::supports_emoji(color, 0, "😀😀"));
    assert!(!v7_text::discovery::supports_emoji(color, 0, "🇱🇧"));
    assert!(!v7_text::discovery::supports_emoji(
        color,
        0,
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}"
    ));
}

fn newer_fallthrough(index: &Index, color: &[u8]) {
    let mut newer = index.clone();
    let Some(mut old) = newer.faces.first().cloned() else {
        assert!(!newer.faces.is_empty());
        return;
    };
    old.family = "Segoe UI Emoji".into();
    old.sidecar = false;
    old.coverage = [u64::MAX; 4];
    newer.faces.insert(0, old);
    let order = candidates(&newer, "🫨", "Missing", &[]);
    assert_eq!(order, [0, 1]);
    let selected = order.into_iter().find(|&i| {
        v7_text::discovery::supports(
            if i == 0 {
                include_bytes!("fonts/Latin.ttf").as_slice()
            } else {
                color
            },
            0,
            "🫨",
        )
    });
    assert_eq!(
        selected,
        Some(1),
        "older system face must fall through by cmap"
    );
}

#[test]
#[ignore = "requires cargo xtask sidecar; compares cmap-only and shaped flag coverage"]
fn real_noto_flags_reject_a_face_with_only_component_glyphs() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../build/sidecar/fonts/NotoColorEmoji.ttf");
    let font = std::fs::read(path).unwrap();
    let mut components = font.clone();
    let directory = components
        .windows(4)
        .position(|tag| tag == b"GSUB")
        .unwrap();
    // Remove sequence ligatures while retaining the real font's component cmap.
    components[directory..directory + 4].copy_from_slice(b"TEST");
    for flag in [
        "🇱🇧",
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    ] {
        assert!(
            v7_text::discovery::supports(&components, 0, flag),
            "historical absent-sidecar cmap coverage"
        );
        assert!(
            !v7_text::discovery::supports_emoji(&components, 0, flag),
            "split component glyphs must fall through"
        );
        assert!(
            v7_text::discovery::supports_emoji(&font, 0, flag),
            "Noto must cover the full flag"
        );
    }
}

fn nerd_index(nerd: bool) -> Index {
    let mut faces = vec![
        ("Cascadia Mono", true),
        ("Consolas", false),
        ("Segoe UI Symbol", false),
        ("Wingdings", false),
        ("Noto Emoji", true),
        ("Cascadia Mono NF", true),
        ("Noto Color Emoji", true),
        ("Segoe UI Emoji", false),
    ];
    if !nerd {
        faces.retain(|(family, _)| *family != "Cascadia Mono NF");
    }
    Index {
        signature: 0,
        faces: faces
            .into_iter()
            .map(|(family, sidecar)| Face {
                family: family.into(),
                path: format!("{family}.ttf"),
                index: 0,
                style: 400,
                coverage: [u64::MAX; 4],
                sidecar,
            })
            .collect(),
    }
}
fn families(index: &Index, cluster: &str, configured: &str) -> Vec<String> {
    candidates(index, cluster, configured, &[])
        .into_iter()
        .filter_map(|i| index.faces.get(i).map(|face| face.family.clone()))
        .collect()
}

#[test]
fn nerd_font_sidecar_follows_the_primary_for_nerd_font_symbols() {
    let index = nerd_index(true);
    // Powerline branch, Font Awesome folder and bolt, a Seti icon, a Material
    // Design icon in plane 15 and the IEC power symbol.
    for cluster in [
        "\u{e0a0}",
        "\u{f07c}",
        "\u{f0e7}",
        "\u{e5ff}",
        "\u{f0001}",
        "\u{23fb}",
    ] {
        let order = families(&index, cluster, "Cascadia Mono");
        assert_eq!(
            order.get(..4),
            Some(
                [
                    "Cascadia Mono",
                    "Consolas",
                    "Cascadia Mono NF",
                    "Segoe UI Emoji"
                ]
                .map(String::from)
                .as_slice()
            ),
            "{cluster:?}"
        );
    }
    // Text and emoji the primary lacks keep their earlier order.
    let absent = nerd_index(false);
    for cluster in ["A", "😀", "⚡", "♥", "日"] {
        let mut order = families(&index, cluster, "Cascadia Mono");
        order.retain(|family| family != "Cascadia Mono NF");
        assert_eq!(
            order,
            families(&absent, cluster, "Cascadia Mono"),
            "{cluster}"
        );
    }
}

#[test]
fn symbols_nerd_font_comes_first_for_nerd_font_symbols() {
    // Ghostty's own fallback: the non-Mono Symbols Nerd Font, whose icons are
    // drawn up to two cells wide. A sidecar copy or an installed one is
    // preferred to Cascadia Mono NF, whose icons are squeezed into one cell.
    for sidecar in [true, false] {
        let mut index = nerd_index(true);
        index.faces.push(Face {
            family: "Symbols Nerd Font".into(),
            path: "SymbolsNerdFont-Regular.ttf".into(),
            index: 0,
            style: 400,
            coverage: [u64::MAX; 4],
            sidecar,
        });
        for cluster in ["\u{e0a0}", "\u{f07c}", "\u{f0001}", "\u{23fb}"] {
            assert_eq!(
                families(&index, cluster, "Cascadia Mono").get(..4),
                Some(
                    [
                        "Cascadia Mono",
                        "Consolas",
                        "Symbols Nerd Font",
                        "Cascadia Mono NF"
                    ]
                    .map(String::from)
                    .as_slice()
                ),
                "{cluster:?} sidecar={sidecar}"
            );
        }
        // Emoji and text never reach it before their own fonts.
        for cluster in ["A", "😀", "⚡"] {
            let mut order = families(&index, cluster, "Cascadia Mono");
            order.retain(|family| family != "Symbols Nerd Font");
            assert_eq!(order, families(&nerd_index(true), cluster, "Cascadia Mono"));
        }
    }
}

#[test]
fn nerd_font_absent_leaves_symbol_fallback_unchanged() {
    let index = nerd_index(false);
    assert_eq!(
        families(&index, "\u{e0a0}", "Cascadia Mono"),
        [
            "Cascadia Mono",
            "Consolas",
            "Segoe UI Emoji",
            "Segoe UI Symbol",
            "Wingdings",
            "Noto Emoji",
            "Noto Color Emoji"
        ]
    );
}

#[test]
fn configured_nerd_font_family_is_the_primary() {
    let index = nerd_index(true);
    for cluster in ["A", "\u{e0a0}"] {
        assert_eq!(
            families(&index, cluster, "cascadia mono nf")
                .first()
                .map(String::as_str),
            Some("Cascadia Mono NF")
        );
    }
}

#[test]
#[ignore = "requires cargo xtask sidecar; real upstream font, not an approved golden fixture"]
fn real_nerd_font_sidecar_is_named_and_covers_prompt_symbols() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/sidecar/fonts");
    let data = std::fs::read(root.join("SymbolsNerdFont-Regular.ttf")).unwrap();
    let faces = v7_text::discovery::inspect(&data, "SymbolsNerdFont-Regular.ttf", true);
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].family, v7_text::discovery::SYMBOLS_FAMILY);
    assert_eq!(faces[0].style, 400);
    for cluster in [
        "\u{e0a0}",
        "\u{f07c}",
        "\u{f0e7}",
        "\u{e5ff}",
        "\u{f0001}",
        "\u{23fb}",
    ] {
        assert!(
            v7_text::discovery::supports(&data, 0, cluster),
            "{cluster:?}"
        );
    }
    let plain = std::fs::read(root.join("CascadiaMono.ttf")).unwrap();
    assert!(!v7_text::discovery::supports(&plain, 0, "\u{e0a0}"));
}
