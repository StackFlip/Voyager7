#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{Cell, RowLayout};

fn cells(text: &str) -> Vec<Cell<'_>> {
    text.graphemes(true)
        .map(|text| Cell { text, width: 1 })
        .collect()
}

#[test]
fn cursor_combining_and_selection() {
    let input = cells("AB لمّا C");
    let mut row = RowLayout::new(64, 512, 128);
    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    assert_eq!(row.logical_to_visual(), &[0, 1, 2, 5, 4, 3, 6, 7]);
    assert_eq!(row.visual_to_logical()[5], 3);
    let copied: String = input
        .iter()
        .enumerate()
        .filter(|(i, _)| (3..6).contains(i))
        .map(|(i, cell)| {
            let visual = row.logical_to_visual()[i];
            assert_eq!(usize::from(row.visual_to_logical()[usize::from(visual)]), i);
            cell.text
        })
        .collect();
    assert_eq!(copied, "لمّا");
}

#[test]
fn borders_and_suffix_keep_columns() {
    for text in ["│ 1 │ هذا ملف تجريبي │", "File: مرحبا.txt"] {
        let input = cells(text);
        let mut row = RowLayout::new(64, 512, 128);
        row.resolve(
            &input,
            v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
            v7_text::bidi::Context::default(),
        );
        for (i, cell) in input.iter().enumerate() {
            if cell.text == "│" || cell.text == "." {
                assert_eq!(usize::from(row.logical_to_visual()[i]), i);
            }
        }
    }
}

#[test]
fn wide_cell_is_an_indivisible_unit() {
    let mut input = cells("\u{202e}اب中ج\u{202c}");
    input[3].width = 2;
    let mut row = RowLayout::new(16, 128, 64);
    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    assert_eq!(row.logical_to_visual(), &[0, 5, 4, 2, 3, 1, 6]);
}

#[test]
fn isolate_controls_can_share_terminal_cells() {
    let mut row = RowLayout::new(8, 1024, 64);
    let input = [
        Cell {
            text: "[\u{2067}",
            width: 1,
        },
        Cell {
            text: "ا",
            width: 1,
        },
        Cell {
            text: "ب\u{2069}",
            width: 1,
        },
        Cell {
            text: "]",
            width: 1,
        },
    ];
    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context {
            before: Some("[\u{2067}"),
            after: Some(")\u{2069}"),
        },
    );
    assert_eq!(row.logical_to_visual(), &[0, 2, 1, 3]);
    assert_eq!(row.visual_to_logical(), &[0, 2, 1, 3]);

    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    let font = include_bytes!("fonts/CascadiaMono.ttf");
    let mut engine = v7_text::Engine::new(&[font], v7_text::Limits::default()).unwrap();
    let attrs = v7_text::Attrs::new().family(v7_text::Family::Name("Cascadia Mono"));
    row.shape(&mut engine, &attrs, 16.0, 10);
    for logical in 0..4 {
        assert!(
            row.glyphs()
                .iter()
                .any(|glyph| usize::from(glyph.logical_column) == logical)
        );
    }
}

#[test]
fn isolate_brackets_stay_at_their_mapped_columns() {
    use v7_text::bidi::{Base, Context, Mode};

    let mut input = cells("Explicit RLI isolate: [العربية 123 (أ)] / LTR end");
    let open = input.iter().position(|cell| cell.text == "[").unwrap();
    let close = input.iter().position(|cell| cell.text == "]").unwrap();
    input[open].text = "[\u{2067}";
    input[close - 1].text = ")\u{2069}";
    let mut row = RowLayout::new(80, 1024, 256);
    row.resolve(&input, Mode::Implicit(Base::Ltr), Context::default());
    let font = include_bytes!("fonts/CascadiaMono.ttf");
    let mut engine = v7_text::Engine::new(&[font], v7_text::Limits::default()).unwrap();
    let attrs = v7_text::Attrs::new().family(v7_text::Family::Name("Cascadia Mono"));
    row.shape(&mut engine, &attrs, 16.0, 10);
    for bracket in [open, close] {
        let visual = row.logical_to_visual()[bracket];
        assert_eq!(usize::from(visual), bracket);
        let glyph = row
            .glyphs()
            .iter()
            .find(|glyph| usize::from(glyph.logical_column) == bracket)
            .unwrap();
        assert_eq!(glyph.visual_column, visual);
    }
}

// Exhaustive bounded property test: every length <= 5 over these bidi/width classes.
#[test]
fn maps_are_inverse_permutations() {
    let alphabet = [
        Cell {
            text: "a",
            width: 1,
        },
        Cell {
            text: "ب",
            width: 1,
        },
        Cell {
            text: "中",
            width: 2,
        },
        Cell {
            text: " ",
            width: 1,
        },
        Cell {
            text: "مّ",
            width: 1,
        },
        Cell { text: "", width: 1 },
    ];
    let mut row = RowLayout::new(16, 128, 64);
    for base in [v7_text::bidi::Base::Ltr, v7_text::bidi::Base::Rtl] {
        for length in 0..=5 {
            for mut code in 0..6_usize.pow(length) {
                let mut input = Vec::new();
                for _ in 0..length {
                    input.push(alphabet[code % 6]);
                    code /= 6;
                }
                row.resolve(
                    &input,
                    v7_text::bidi::Mode::Implicit(base),
                    v7_text::bidi::Context::default(),
                );
                let columns: usize = input.iter().map(|c| usize::from(c.width)).sum();
                assert_eq!(row.logical_to_visual().len(), columns);
                for (logical, &visual) in row.logical_to_visual().iter().enumerate() {
                    assert_eq!(
                        usize::from(row.visual_to_logical()[usize::from(visual)]),
                        logical
                    );
                }
                if base == v7_text::bidi::Base::Ltr
                    && !input.iter().any(|c| c.text.contains(['ب', 'م']))
                {
                    assert!(!row.used_bidi());
                    assert!(
                        row.logical_to_visual()
                            .iter()
                            .enumerate()
                            .all(|(i, &v)| i == usize::from(v))
                    );
                }
            }
        }
    }
}

#[test]
fn explicit_mode_is_identity() {
    let mut row = RowLayout::new(16, 128, 64);
    row.resolve(
        &cells("مرحبا"),
        v7_text::bidi::Mode::Explicit,
        v7_text::bidi::Context::default(),
    );
    assert!(!row.used_bidi());
    assert_eq!(row.logical_to_visual(), &[0, 1, 2, 3, 4]);
}

#[test]
#[should_panic(expected = "u32::from(column)")]
fn column_cap_is_asserted_before_growth() {
    let mut row = RowLayout::new(1, 128, 64);
    row.resolve(
        &[Cell {
            text: "中",
            width: 2,
        }],
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
}

#[test]
#[should_panic(expected = "self.text.len() + text.len()")]
fn byte_cap_is_asserted_before_growth() {
    let mut row = RowLayout::new(8, 4, 64);
    row.resolve(
        &cells("ب"),
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
}

#[test]
fn trailing_empty_cells_reset_to_ltr() {
    let mut input = cells("اب");
    input.extend([Cell { text: "", width: 1 }; 3]);
    let mut row = RowLayout::new(8, 64, 64);
    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    assert_eq!(row.logical_to_visual(), &[1, 0, 2, 3, 4]);
    row.resolve(
        &cells("abc"),
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    assert!(!row.used_bidi());
    assert_eq!(row.logical_to_visual(), &[0, 1, 2]);
    assert!(
        row.directions()
            .iter()
            .all(|&d| d == v7_text::Direction::LeftToRight)
    );
}

#[test]
fn trailing_empty_cells_reset_to_rtl() {
    let mut input = cells("اب");
    input.extend([Cell { text: "", width: 1 }; 3]);
    let mut row = RowLayout::new(8, 64, 64);
    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Rtl),
        v7_text::bidi::Context::default(),
    );
    assert_eq!(row.logical_to_visual(), &[4, 3, 2, 1, 0]);
}

#[test]
fn borders_are_strong_l_and_keep_columns_at_ltr_base() {
    let input = cells("│ 1 │ هذا ملف تجريبي │");
    let mut row = RowLayout::new(64, 512, 128);
    row.resolve(
        &input,
        v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
        v7_text::bidi::Context::default(),
    );
    for (i, cell) in input.iter().enumerate() {
        if cell.text == "│" || cell.text == "1" {
            assert_eq!(usize::from(row.logical_to_visual()[i]), i);
        }
    }
    for c in ['\u{2500}', '\u{259f}'] {
        assert!(v7_text::bidi::classify(&c.to_string()).ltr);
    }
    assert!(!v7_text::bidi::classify("123 .").ltr);
}

#[test]
fn paragraph_policy() {
    use v7_text::bidi::{Base, BaseSetting, classify, paragraph_base};
    for (text, expected) in [
        ("المادة 1", Base::Rtl),
        ("مرحبا.", Base::Rtl),
        ("1. كلُّ شخص", Base::Rtl),
        ("│ 1 │ هذا ملف تجريبي │", Base::Ltr),
        ("│ علا مرحبا │", Base::Ltr),
        ("مرحبا.txt", Base::Ltr),
        ("مرحبا.txt  foo.c", Base::Ltr),
        ("مرحبا  اهلا  كتاب", Base::Rtl),
        ("-rw مرحبا", Base::Ltr),
        ("<DIR> مرحبا", Base::Ltr),
        ("modified: مرحبا", Base::Ltr),
        ("sal@host:~$ مرحبا", Base::Ltr),
        ("PS C:\u{005c}> مرحبا", Base::Ltr),
        ("$ مرحبا", Base::Rtl),
        ("File: مرحبا.txt", Base::Ltr),
        ("هذا نظام Linux جيد.", Base::Ltr),
        ("| مرحبا | 12 |", Base::Rtl),
        ("123 .", Base::Ltr),
    ] {
        let classes = classify(text);
        assert_eq!(
            paragraph_base([classes].into_iter(), false, BaseSetting::Auto),
            expected,
            "{text}"
        );
        assert_eq!(
            paragraph_base([classes].into_iter(), true, BaseSetting::Rtl),
            Base::Ltr
        );
        assert_eq!(
            paragraph_base([classes].into_iter(), false, BaseSetting::Ltr),
            Base::Ltr
        );
        assert_eq!(
            paragraph_base(
                [classes, classify("a")].into_iter(),
                false,
                BaseSetting::Auto
            ),
            Base::Ltr
        );
    }
    assert_eq!(
        paragraph_base(
            [classify("مرحبا"), classify("123")].into_iter(),
            false,
            BaseSetting::Auto
        ),
        Base::Rtl
    );
}
