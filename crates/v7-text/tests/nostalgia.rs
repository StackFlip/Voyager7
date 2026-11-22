//! `v7-nostalgia`: bitmap font table, integer scaling and grid rasterisation.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_text::nostalgia::{self, BitmapFont, PixelGrid};
use v7_text::{Attrs, Bitmap, BitmapFormat, Engine, Family, GlyphRun, Limits};

/// The ANAKRON sidecar as the packager ships it, read from the repo.
fn anakron_file() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/anakron-8x12.v7bf.z"
    ))
    .unwrap()
}

fn anakron() -> BitmapFont {
    BitmapFont::from_file(&anakron_file()).unwrap()
}

fn row(font: &BitmapFont, character: char, y: u16) -> String {
    (0..font.width())
        .map(|x| {
            if font.pixel(character, x, y) {
                '#'
            } else {
                '.'
            }
        })
        .collect()
}

#[test]
fn anakron_table_is_the_pinned_8x12_strike() {
    let font = anakron();
    assert_eq!((font.width(), font.height(), font.ascent()), (8, 12, 10));
    assert_eq!(font.glyph_count(), 2006);
    for present in [
        'A', 'z', '~', 'é', 'Ł', 'Ж', 'Ω', '─', '╭', '░', '█', '\u{e0b0}', '⠿',
    ] {
        assert!(font.contains(present), "{present}");
    }
    for absent in ['ب', '世', '✓', '😀', '\u{fffd}'] {
        assert!(!font.contains(absent), "{absent}");
    }
    // Spot pixels from the BDF: 'H' has two stems and a bar on the baseline's 4th row up.
    let h: Vec<_> = (0..12).map(|y| row(&font, 'H', y)).collect();
    assert_eq!(h[9], h[3], "straight stems");
    assert!(h.iter().any(|r| r.matches('#').count() >= 5), "{h:?}");
    assert_eq!(h[11], "........", "nothing below the descender line");
    assert_eq!(row(&font, 'l', 6), "...##...");
    assert_eq!(
        font.stem(),
        2,
        "2-pixel stems, like the Terminal raster font"
    );
}

#[test]
fn packed_format_round_trips_and_rejects_damage() {
    let font = anakron();
    let packed = font.encode();
    assert_eq!(BitmapFont::parse(&packed).as_ref(), Some(&font));
    assert!(BitmapFont::parse(&packed[..packed.len() - 1]).is_none());
    let mut trailing = packed.clone();
    trailing.push(0);
    assert!(BitmapFont::parse(&trailing).is_none());
    let mut magic = packed.clone();
    magic[0] = b'X';
    assert!(BitmapFont::parse(&magic).is_none());
    let mut ascent = packed.clone();
    ascent[7] = 13;
    assert!(BitmapFont::parse(&ascent).is_none());
    // Second range moved to overlap the first.
    let mut overlap = packed;
    overlap[16..20].copy_from_slice(&0_u32.to_le_bytes());
    assert!(BitmapFont::parse(&overlap).is_none());
}

/// A two-glyph 8x12 font whose `l` stem is `stem` pixels wide.
fn synthetic(stem: usize) -> BitmapFont {
    let mut l = [0_u8; 96];
    let mut box_ = [0_u8; 96];
    for y in 1..10 {
        l[y * 8 + 3..y * 8 + 3 + stem].fill(255);
    }
    box_[6 * 8..7 * 8].fill(255);
    BitmapFont::from_masks(
        8,
        12,
        10,
        [('l', &l[..]), ('─', &box_[..]), ('l', &box_[..])],
    )
    .unwrap()
}

#[test]
fn masks_become_a_font_with_stem_weight() {
    let font = synthetic(2);
    assert_eq!(font.glyph_count(), 2, "duplicates are dropped");
    assert_eq!(row(&font, 'l', 5), "...##...");
    assert_eq!(row(&font, '─', 6), "########");
    assert_eq!(font.stem(), 2);
    assert_eq!(synthetic(1).stem(), 1);
    assert_eq!(synthetic(3).stem(), 3);
    assert_eq!(BitmapFont::parse(&font.encode()).as_ref(), Some(&font));
    assert!(BitmapFont::from_masks(8, 12, 13, []).is_none());
    assert!(BitmapFont::from_masks(8, 12, 10, [('x', &[0_u8; 95][..])]).is_none());
}

#[test]
fn rendering_replicates_whole_pixels() {
    let font = anakron();
    let mut one = vec![0; 96];
    assert!(font.render('g', 1, &mut one));
    for scale in 1..=4_u16 {
        let k = usize::from(scale);
        let mut out = vec![7; 96 * k * k];
        assert!(font.render('g', scale, &mut out));
        let mut expected = vec![0; 96 * k * k];
        nostalgia::upscale(&one, 8, 12, k, &mut expected);
        assert_eq!(out, expected, "scale {scale}");
        assert!(out.iter().all(|v| *v == 0 || *v == 255));
    }
    let mut missing = vec![9; 96];
    assert!(!font.render('世', 1, &mut missing));
    assert!(missing.iter().all(|v| *v == 0));
}

#[test]
fn scale_steps_with_font_size_and_dpi() {
    // Default 12 pt: 100% and 125% stay 8x12; 150% and 200% double; 300% triples.
    for (size, dpi, k) in [
        (12.0, 96, 1),
        (12.0, 120, 1),
        (12.0, 144, 2),
        (12.0, 192, 2),
        (12.0, 240, 3),
        (12.0, 288, 3),
        (17.9, 96, 1),
        (18.0, 96, 2),
        (24.0, 96, 2),
        (30.0, 96, 3),
        (9.0, 96, 1),
        (1.0, 96, 1),
        (128.0, 384, 16),
        (f32::NAN, 96, 1),
        (12.0, 0, 1),
    ] {
        assert_eq!(nostalgia::scale(size, dpi), k, "{size} pt at {dpi} DPI");
    }
    // Monotonic in both inputs, so font-size actions step it predictably.
    let mut previous = 1;
    for tenth in 10..=1280_u16 {
        let k = nostalgia::scale(f32::from(tenth) / 10.0, 96);
        assert!(k >= previous);
        previous = k;
    }
}

#[test]
fn smear_widens_strokes_to_the_right() {
    let mut mask = vec![0, 255, 0, 0, 0, 0, 0, 0, 255, 0];
    nostalgia::smear(&mut mask, 5, 2);
    assert_eq!(mask, vec![0, 255, 255, 255, 0, 0, 0, 0, 255, 255]);
}

#[test]
fn snap_rounds_to_whole_logical_pixels() {
    assert_eq!(
        [-3, -1, 0, 1, 2, 3, 5].map(|v| nostalgia::snap(v, 2)),
        [-4, -2, 0, 2, 2, 4, 6]
    );
    assert_eq!(nostalgia::snap(4, 3), 3);
    assert_eq!(nostalgia::snap(5, 1), 5);
}

#[test]
fn base_grid_sprites_join_and_tile_at_every_scale() {
    let mut scratch = vec![0; 2 * 96];
    for scale in 1..=3_u16 {
        let k = usize::from(scale);
        let mut base = vec![0; 96];
        assert!(nostalgia::sprite('─', (8, 12), 1, &mut scratch, &mut base));
        let mut out = vec![0; 96 * k * k];
        assert!(nostalgia::sprite(
            '─',
            (8, 12),
            scale,
            &mut scratch,
            &mut out
        ));
        let mut expected = vec![0; 96 * k * k];
        nostalgia::upscale(&base, 8, 12, k, &mut expected);
        assert_eq!(out, expected);
        // The horizontal line runs edge to edge, so neighbours join.
        let lit: Vec<_> = (0..12 * k).filter(|y| out[y * 8 * k] == 255).collect();
        assert!(!lit.is_empty());
        assert!(lit.iter().all(|y| out[y * 8 * k + 8 * k - 1] == 255));
        // ▒ is a checkerboard whose phase continues into the next cell (even width).
        let mut shade = vec![0; 96 * k * k];
        assert!(nostalgia::sprite(
            '▒',
            (8, 12),
            scale,
            &mut scratch,
            &mut shade
        ));
        let w = 8 * k;
        for y in 0..12 * k {
            let first = shade[y * w] == 255;
            let last = shade[y * w + w - 1] == 255;
            assert_ne!(first, last, "phase seam at row {y}, scale {scale}");
        }
    }
    let mut out = vec![0; 96];
    assert!(!nostalgia::sprite('A', (8, 12), 1, &mut scratch, &mut out));
}

#[test]
fn joining_scripts_keep_device_resolution() {
    assert!(nostalgia::device_grid("ب"));
    assert!(nostalgia::device_grid("لا"));
    assert!(!nostalgia::device_grid("世"));
    assert!(!nostalgia::device_grid("✓"));
    assert!(!nostalgia::device_grid("א"));
    let (thin, anakron) = (synthetic(1), anakron());
    // Fallback strokes are widened to the bitmap font's stem weight.
    assert_eq!(
        PixelGrid::for_cluster(&thin, 1, "ب"),
        PixelGrid {
            scale: 1,
            smear: 0,
            device: false
        }
    );
    assert_eq!(
        PixelGrid::for_cluster(&anakron, 1, "ب"),
        PixelGrid {
            scale: 1,
            smear: 0,
            device: false
        },
        "no smear for Arabic on the 12-pixel grid"
    );
    assert_eq!(
        PixelGrid::for_cluster(&anakron, 1, "✓"),
        PixelGrid {
            scale: 1,
            smear: 1,
            device: false
        }
    );
    assert_eq!(
        PixelGrid::for_cluster(&anakron, 3, "世"),
        PixelGrid {
            scale: 3,
            smear: 1,
            device: false
        }
    );
    assert_eq!(
        PixelGrid::for_cluster(&anakron, 2, "ب"),
        PixelGrid {
            scale: 2,
            smear: 2,
            device: true
        }
    );
    assert_eq!(
        PixelGrid::for_cluster(&anakron, 3, "ب"),
        PixelGrid {
            scale: 3,
            smear: 4,
            device: true
        }
    );
    assert_eq!(
        PixelGrid::for_cluster(&thin, 2, "ب"),
        PixelGrid {
            scale: 2,
            smear: 0,
            device: true
        }
    );
}

fn shaped(engine: &mut Engine, text: &str, family: &str, size: f32) -> GlyphRun {
    let mut run = GlyphRun::new(64);
    engine.shape(
        text,
        &Attrs::new().family(Family::Name(family)),
        size,
        &mut run,
    );
    run
}

#[test]
fn logical_grid_glyphs_are_whole_binary_blocks() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    for scale in 1..=3_u16 {
        let size = 10.0 * f32::from(scale);
        for glyph in shaped(&mut engine, "aBم", "Cascadia Mono", size).glyphs() {
            let grid = PixelGrid {
                scale,
                smear: 1,
                device: false,
            };
            engine.rasterize_grid(glyph, size, grid, &mut bitmap);
            assert_eq!(bitmap.format(), BitmapFormat::Alpha);
            let k = i32::from(scale);
            assert_eq!(bitmap.left() % k, 0);
            assert_eq!(bitmap.top() % k, 0);
            assert_eq!(bitmap.width() % u32::from(scale), 0);
            assert_eq!(bitmap.height() % u32::from(scale), 0);
            let (w, data) = (bitmap.width() as usize, bitmap.data());
            assert!(data.iter().all(|v| *v == 0 || *v == 255));
            assert!(data.contains(&255), "glyph {} vanished", glyph.glyph_id());
            for (index, value) in data.iter().enumerate() {
                let (x, y) = (index % w, index / w);
                let k = usize::from(scale);
                assert_eq!(
                    *value,
                    data[(y - y % k) * w + x - x % k],
                    "block at {x},{y}"
                );
            }
            // The same glyph at scale 1 and logical size, enlarged, is identical.
            let first = (bitmap.left(), bitmap.top(), data.to_vec());
            engine.rasterize_grid(
                glyph,
                size / f32::from(scale),
                PixelGrid { scale: 1, ..grid },
                &mut bitmap,
            );
            let mut expected = vec![0; first.2.len()];
            nostalgia::upscale(
                bitmap.data(),
                bitmap.width() as usize,
                bitmap.height() as usize,
                usize::from(scale),
                &mut expected,
            );
            assert_eq!((bitmap.left() * k, bitmap.top() * k, expected), first);
        }
    }
}

#[test]
fn device_grid_glyphs_are_binary_at_full_resolution() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    let run = shaped(&mut engine, "بب", "Cascadia Mono", 24.0);
    for glyph in run.glyphs() {
        engine.rasterize(glyph, 24.0, &mut bitmap);
        let smooth = (bitmap.left(), bitmap.top(), bitmap.width(), bitmap.height());
        engine.rasterize_grid(
            glyph,
            24.0,
            PixelGrid {
                scale: 2,
                smear: 1,
                device: true,
            },
            &mut bitmap,
        );
        assert_eq!(
            (bitmap.left(), bitmap.top(), bitmap.height()),
            (smooth.0, smooth.1, smooth.3)
        );
        assert_eq!(bitmap.width(), smooth.2 + 1, "one smear column");
        assert!(bitmap.data().iter().all(|v| *v == 0 || *v == 255));
    }
}

#[test]
fn colour_emoji_are_unchanged() {
    let mut engine = Engine::new(
        &[include_bytes!("golden-fixtures/CosmicTestEmoji.ttf")],
        Limits::default(),
    )
    .unwrap();
    let run = shaped(&mut engine, "\u{26a1}\u{fe0f}", "CosmicTestEmoji", 24.0);
    let glyph = &run.glyphs()[0];
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    engine.rasterize(glyph, 24.0, &mut bitmap);
    assert_eq!(bitmap.format(), BitmapFormat::Rgba);
    let colour = (
        bitmap.left(),
        bitmap.top(),
        bitmap.width(),
        bitmap.data().to_vec(),
    );
    for device in [false, true] {
        engine.rasterize_grid(
            glyph,
            24.0,
            PixelGrid {
                scale: 2,
                smear: 1,
                device,
            },
            &mut bitmap,
        );
        assert_eq!(bitmap.format(), BitmapFormat::Rgba);
        assert_eq!(
            (
                bitmap.left(),
                bitmap.top(),
                bitmap.width(),
                bitmap.data().to_vec()
            ),
            colour
        );
    }
}

#[test]
fn plain_rasterizing_is_untouched_by_the_bitmap_font() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let run = shaped(&mut engine, "a", "Cascadia Mono", 20.0);
    let mut bitmap = Bitmap::new(256 * 256 * 4);
    engine.rasterize(&run.glyphs()[0], 20.0, &mut bitmap);
    let smooth = bitmap.data().to_vec();
    assert!(smooth.iter().any(|v| *v != 0 && *v != 255));
    engine.set_bitmap_font(Some(std::sync::Arc::new(anakron())));
    assert_eq!(engine.bitmap_font().unwrap().width(), 8);
    engine.rasterize(&run.glyphs()[0], 20.0, &mut bitmap);
    assert_eq!(bitmap.data(), smooth);
    engine.set_bitmap_font(None);
    assert!(engine.bitmap_font().is_none());
}

#[test]
fn notice_travels_with_the_table() {
    let notice =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/ANAKRON-OFL.txt"))
            .unwrap();
    assert!(notice.contains("SIL Open Font License, Version 1.1"));
    assert!(notice.contains("Copyright 2025 The ANAKRON Project Authors"));
    assert!(notice.contains("6308ba734086d8e50780ce114cf17a718df0a2a7"));
    assert!(notice.contains(&format!("fonts\\{}", nostalgia::ANAKRON_FILE)));
    assert_eq!(nostalgia::ANAKRON_FILE, "anakron-8x12.v7bf.z");
}

#[test]
fn sidecar_file_loads_compressed_or_raw() {
    let font = anakron();
    assert_eq!(font.glyph_count(), 2006);
    assert_eq!(BitmapFont::from_file(&font.encode()).as_ref(), Some(&font));
}

#[test]
fn damaged_sidecar_files_are_rejected() {
    let file = anakron_file();
    let raw = anakron().encode();
    let mut flipped = file.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0x55;
    let mut header = file.clone();
    header[0] = 0;
    let mut short_raw = raw.clone();
    short_raw.pop();
    let garbage = miniz_oxide::deflate::compress_to_vec_zlib(b"not a V7BF table", 6);
    // A zip bomb: far more than any strike once inflated.
    let bomb = miniz_oxide::deflate::compress_to_vec_zlib(&vec![0_u8; 8 << 20], 6);
    for (name, data) in [
        ("empty", Vec::new()),
        ("truncated", file[..file.len() / 2].to_vec()),
        ("flipped", flipped),
        ("header", header),
        ("short raw", short_raw),
        ("garbage", garbage),
        ("bomb", bomb),
        ("text", b"V7BF".to_vec()),
    ] {
        assert!(BitmapFont::from_file(&data).is_none(), "{name}");
    }
}

#[test]
fn anakron_draws_when_its_file_loads_and_terminal_is_never_read() {
    use nostalgia::{Source, Strike, choose};
    let terminal_reads = std::cell::Cell::new(0);
    let choice = choose(
        Strike::Anakron,
        || nostalgia::anakron(Some(&anakron_file())),
        || {
            terminal_reads.set(terminal_reads.get() + 1);
            Ok(synthetic(2))
        },
    );
    assert_eq!(
        terminal_reads.get(),
        0,
        "Terminal read although ANAKRON loaded"
    );
    assert_eq!(choice.font.as_ref(), Some(&anakron()));
    assert_eq!(choice.source, Some(Source::Anakron));
    assert_eq!(choice.note, None);
    assert_eq!(Source::Anakron.label(), "ANAKRON 8x12");
}

#[test]
fn missing_anakron_file_falls_back_to_terminal() {
    use nostalgia::{Source, Strike, Unavailable, choose};
    assert_eq!(nostalgia::anakron(None).err(), Some(Unavailable::Missing));
    let choice = choose(
        Strike::Anakron,
        || nostalgia::anakron(None),
        || Ok(synthetic(2)),
    );
    assert_eq!(choice.font.as_ref(), Some(&synthetic(2)));
    assert_eq!(
        choice.source,
        Some(Source::TerminalForAnakron(Unavailable::Missing))
    );
    let note = choice.note.unwrap();
    assert!(note.contains("anakron-8x12.v7bf.z is missing"), "{note}");
    assert!(note.contains("using the Terminal raster font"), "{note}");
    assert!(
        choice
            .source
            .unwrap()
            .label()
            .starts_with("Terminal raster font"),
        "{}",
        choice.source.unwrap().label()
    );
}

#[test]
fn corrupt_anakron_file_falls_back_to_terminal() {
    use nostalgia::{Source, Strike, Unavailable, choose};
    let file = anakron_file();
    for damaged in [&file[..100], b"".as_slice(), b"V7BF\x01".as_slice()] {
        assert_eq!(
            nostalgia::anakron(Some(damaged)).err(),
            Some(Unavailable::Corrupt)
        );
        let choice = choose(
            Strike::Anakron,
            || nostalgia::anakron(Some(damaged)),
            || Ok(synthetic(2)),
        );
        assert_eq!(
            choice.source,
            Some(Source::TerminalForAnakron(Unavailable::Corrupt))
        );
        assert!(choice.note.unwrap().contains("is corrupt"));
        assert_eq!(choice.font.as_ref(), Some(&synthetic(2)));
    }
}

#[test]
fn terminal_request_falls_back_to_the_anakron_file() {
    use nostalgia::{Source, Strike, choose};
    let choice = choose(
        Strike::Terminal,
        || nostalgia::anakron(Some(&anakron_file())),
        || Err("no 8x12 strike".into()),
    );
    assert_eq!(choice.font.as_ref(), Some(&anakron()));
    assert_eq!(choice.source, Some(Source::AnakronForTerminal));
    assert!(
        choice
            .note
            .unwrap()
            .contains("Terminal raster font is unavailable (no 8x12 strike); using ANAKRON")
    );
    let anakron_reads = std::cell::Cell::new(0);
    let terminal = choose(
        Strike::Terminal,
        || {
            anakron_reads.set(anakron_reads.get() + 1);
            nostalgia::anakron(None)
        },
        || Ok(synthetic(2)),
    );
    assert_eq!(
        anakron_reads.get(),
        0,
        "ANAKRON read although Terminal loaded"
    );
    assert_eq!(terminal.source, Some(Source::Terminal));
    assert_eq!(terminal.note, None);
}

#[test]
fn without_either_strike_nostalgia_is_off_and_says_why() {
    use nostalgia::{Strike, choose};
    for strike in [Strike::Anakron, Strike::Terminal] {
        let choice = choose(
            strike,
            || nostalgia::anakron(None),
            || Err("no 8x12 strike".into()),
        );
        assert_eq!(choice.font, None);
        assert_eq!(choice.source, None);
        let note = choice.note.unwrap();
        assert!(
            note.contains("is missing")
                && note.contains("no 8x12 strike")
                && note.contains("nostalgia is off"),
            "{note}"
        );
    }
}

#[test]
fn cells_choose_one_source_per_character() {
    use nostalgia::CellSource::{Bitmap, Sprite, Text};
    let anakron = anakron();
    assert!(anakron.covers_sprites());
    // ANAKRON has the whole sprite range, so it draws box drawing itself,
    // with or without --no-sprites.
    for sprites in [true, false] {
        assert_eq!(anakron.cell_source("─", sprites, false), Bitmap('─'));
        assert_eq!(
            anakron.cell_source("\u{e0b0}", sprites, false),
            Bitmap('\u{e0b0}')
        );
    }
    assert_eq!(anakron.cell_source("a", true, false), Bitmap('a'));
    assert_eq!(
        anakron.cell_source("(", true, true),
        Bitmap(')'),
        "mirrored in RTL"
    );
    assert_eq!(anakron.cell_source("a", true, true), Bitmap('a'));
    for text in ["ب", "世", "\u{26a1}", "e\u{301}", "", "ab"] {
        assert_eq!(anakron.cell_source(text, true, false), Text, "{text:?}");
    }
    // A strike without the whole range leaves all of it to the sprites, so the
    // lines of two designs never have to meet.
    let partial = synthetic(2);
    assert!(!partial.covers_sprites());
    assert!(partial.contains('─'));
    assert_eq!(partial.cell_source("─", true, false), Sprite('─'));
    assert_eq!(partial.cell_source("╭", true, false), Sprite('╭'));
    assert_eq!(
        partial.cell_source("─", false, false),
        Bitmap('─'),
        "--no-sprites"
    );
    assert_eq!(partial.cell_source("╭", false, false), Text);
    assert_eq!(nostalgia::mirror('«'), '»');
    assert_eq!(nostalgia::mirror(']'), '[');
    assert_eq!(nostalgia::mirror('x'), 'x');
}

#[test]
fn fallback_text_fills_the_bitmap_cell_height() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    assert!(engine.nostalgia_size(&attrs).is_none());
    engine.set_bitmap_font(Some(std::sync::Arc::new(anakron())));
    let size = engine.nostalgia_size(&attrs).unwrap();
    let metrics = engine.font_metrics(&attrs, size).unwrap();
    assert!(
        (metrics.ascent + metrics.descent - 12.0).abs() < 0.01,
        "{metrics:?}"
    );
}
