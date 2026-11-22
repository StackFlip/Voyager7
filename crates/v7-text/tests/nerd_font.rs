//! Nerd Font constraints: the cases of Ghostty's `Glyph.zig` "Constraints" and
//! `renderer/cell.zig` `constraintWidth` tests, with the same numbers.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    clippy::unreadable_literal
)]
use v7_text::nerd_font::{
    Align, Constraint, FaceMetrics, GlyphSize, GridMetrics, Height, Size, constraint,
    constraint_width, is_symbol, render_constraint,
};

/// Ghostty's test grid: `JetBrains Mono` through `CoreText` at 12 pt, 96 DPI.
fn metrics() -> GridMetrics {
    GridMetrics {
        cell_width: 10.0,
        cell_height: 22.0,
        cell_baseline: 5.0,
        icon_height: 21.12,
        icon_height_single: 44.48 / 3.0,
        face_width: 9.6,
        face_height: 21.12,
        face_y: 0.2,
    }
}

fn approx(expected: GlyphSize, actual: GlyphSize) {
    for (e, a) in [
        (expected.width, actual.width),
        (expected.height, actual.height),
        (expected.x, actual.x),
        (expected.y, actual.y),
    ] {
        assert!(
            (e - a).abs() < 1e-6,
            "expected {expected:?}, got {actual:?}"
        );
    }
}

#[test]
fn none_leaves_ascii_alone() {
    let x = GlyphSize {
        width: 6.784,
        height: 15.28,
        x: 1.408,
        y: 4.84,
    };
    for width in [1, 2] {
        approx(x, Constraint::NONE.constrain(x, &metrics(), width));
    }
}

#[test]
fn fit_shrinks_an_oversized_symbol_to_one_cell() {
    let square = GlyphSize {
        width: 10.272,
        height: 10.272,
        x: 2.864,
        y: 5.304,
    };
    let fit = Constraint {
        size: Size::Fit,
        ..Constraint::NONE
    };
    let m = metrics();
    approx(
        GlyphSize {
            width: m.face_width,
            height: m.face_width,
            x: 0.0,
            y: 5.64,
        },
        fit.constrain(square, &m, 1),
    );
    approx(square, fit.constrain(square, &m, 2));
}

#[test]
fn cover_centres_an_emoji_across_two_cells() {
    let emoji = Constraint {
        size: Size::Cover,
        align_horizontal: Align::Center,
        align_vertical: Align::Center,
        pad_left: 0.025,
        pad_right: 0.025,
        ..Constraint::NONE
    };
    let glyph = GlyphSize {
        width: 20.0,
        height: 20.0,
        x: 0.46,
        y: 1.0,
    };
    approx(
        GlyphSize {
            width: 18.72,
            height: 18.72,
            x: 0.44,
            y: 1.4,
        },
        emoji.constrain(glyph, &metrics(), 2),
    );
}

#[test]
fn nerd_font_default_scales_to_one_cell_and_keeps_size_in_two() {
    let c = constraint(0xea61).unwrap();
    assert_eq!(c.size, Size::FitCover1);
    assert_eq!(c.height, Height::Icon);
    assert_eq!(c.align_horizontal, Align::Center1);
    assert_eq!(c.align_vertical, Align::Center1);
    // nf-cod-lightbulb from Symbols Only; part of a scale group.
    let bulb = GlyphSize {
        width: 9.015625,
        height: 13.015625,
        x: 3.015625,
        y: 3.76525,
    };
    approx(
        GlyphSize {
            width: 7.2125,
            height: 10.4125,
            x: 0.8125,
            y: 5.950_695_224_719_102,
        },
        c.constrain(bulb, &metrics(), 1),
    );
    approx(
        GlyphSize {
            width: bulb.width,
            height: bulb.height,
            x: 1.015625,
            y: 4.748_369_030_898_877_5,
        },
        c.constrain(bulb, &metrics(), 2),
    );
}

#[test]
fn nerd_font_stretch_covers_the_cells_exactly() {
    let c = constraint(0xe0c0).unwrap();
    assert_eq!(c.size, Size::Stretch);
    assert_eq!(c.height, Height::Cell);
    assert_eq!(c.align_horizontal, Align::Start);
    assert_eq!(c.align_vertical, Align::Center1);
    let flame = GlyphSize {
        width: 16.796875,
        height: 16.46875,
        x: -0.796875,
        y: 1.7109375,
    };
    let m = metrics();
    for width in [1_u8, 2] {
        approx(
            GlyphSize {
                width: f64::from(width) * m.cell_width,
                height: m.cell_height,
                x: 0.0,
                y: 0.0,
            },
            c.constrain(flame, &m, width),
        );
    }
}

#[test]
fn table_lookup_matches_ghostty() {
    assert!(constraint(u32::from('A')).is_none());
    assert!(constraint(0x30a2).is_none());
    assert!(constraint(0xff66).is_none());
    assert!(constraint(0x2630).is_some());
    assert!(constraint(0x11_0000).is_none());
    assert!(constraint(u32::MAX).is_none());
    // Every Nerd Font range Voyager7 sends to the sidecar has entries.
    for cp in [
        0xe0a0, 0xf07c, 0xf0e7, 0xe5ff, 0xf_0001, 0x23fb, 0x2b58, 0xf115,
    ] {
        assert!(constraint(cp).is_some(), "{cp:x}");
    }
}

#[test]
fn render_constraint_covers_nerd_fonts_and_bare_private_use() {
    assert_eq!(render_constraint(0xea61), constraint(0xea61).copied());
    // A private use code point outside the Nerd Font table only shrinks to fit.
    assert_eq!(
        render_constraint(0xe100).map(|c| c.size),
        Some(Size::Fit),
        "U+E100"
    );
    assert_eq!(render_constraint(u32::from('a')), None);
    // Other symbol blocks keep their font's own size.
    assert_eq!(render_constraint(0x2714), None);
}

#[test]
fn symbols_follow_ghostty_blocks() {
    for cp in [
        0xe000, 0xf_0000, 0x10_fffd, 0x2192, 0x2714, 0x1f600, 0x2600, 0x2460, 0x1f100,
    ] {
        assert!(is_symbol(cp), "{cp:x}");
    }
    for cp in [u32::from('a'), 0x2500, 0x30a2, 0xf_fffe, 0x10_ffff] {
        assert!(!is_symbol(cp), "{cp:x}");
    }
}

const ICON: u32 = 0xe0a0;
const POWERLINE: u32 = 0xe0b0;
const Z: u32 = 'z' as u32;
const SPACE: u32 = 0x20;

#[test]
fn width_two_when_followed_by_nothing_or_a_space() {
    // symbol->nothing, symbol->space, character->symbol
    assert_eq!(constraint_width(None, ICON, 1, Some(0)), 2);
    assert_eq!(constraint_width(None, ICON, 1, Some(SPACE)), 2);
    assert_eq!(constraint_width(None, ICON, 1, Some(0x2002)), 2);
    assert_eq!(constraint_width(Some(Z), ICON, 1, Some(0)), 2);
}

#[test]
fn width_one_when_crowded_or_at_the_edge() {
    // symbol->character, symbol->no-break space, symbol->end of row
    assert_eq!(constraint_width(None, ICON, 1, Some(Z)), 1);
    assert_eq!(constraint_width(None, ICON, 1, Some(0xa0)), 1);
    assert_eq!(constraint_width(Some(SPACE), ICON, 1, None), 1);
    // symbol->symbol: 1, 1
    assert_eq!(constraint_width(None, ICON, 1, Some(ICON)), 1);
    assert_eq!(constraint_width(Some(ICON), ICON, 1, Some(0)), 1);
    // symbol->space->symbol: 2, 2
    assert_eq!(constraint_width(Some(SPACE), ICON, 1, Some(0)), 2);
}

#[test]
fn powerline_neighbours() {
    // symbol->powerline: 1; powerline->symbol: 2; powerline->nothing/space: 2
    assert_eq!(constraint_width(None, ICON, 1, Some(POWERLINE)), 1);
    assert_eq!(constraint_width(Some(POWERLINE), ICON, 1, Some(0)), 2);
    assert_eq!(constraint_width(None, POWERLINE, 1, Some(0)), 2);
    assert_eq!(constraint_width(None, POWERLINE, 1, Some(SPACE)), 2);
}

#[test]
fn wide_cells_and_plain_text_keep_their_grid_width() {
    assert_eq!(constraint_width(None, 0x1f600, 2, Some(Z)), 2);
    assert_eq!(constraint_width(None, Z, 1, Some(0)), 1);
}

#[test]
fn grid_metrics_follow_ghostty_formulas() {
    // Face box 20 px high (ascent 15, descent 4, gap 1), cap height 11, cell
    // 10x21 with its baseline 5 px above the bottom.
    let m = GridMetrics::new(
        FaceMetrics {
            advance: 10.0,
            ascent: 15.0,
            descent: 4.0,
            line_gap: 1.0,
            cap_height: Some(11.0),
        },
        (10, 21),
        5.0,
    );
    assert_eq!(m.face_width, 10.0);
    assert_eq!(m.face_height, 20.0);
    assert_eq!(m.face_y, 5.0 - 4.5);
    assert_eq!(m.icon_height, 20.0);
    assert_eq!(m.icon_height_single, (2.0 * 11.0 + 20.0) / 3.0);
    let estimated = GridMetrics::new(
        FaceMetrics {
            cap_height: None,
            ..FaceMetrics {
                advance: 10.0,
                ascent: 16.0,
                descent: 4.0,
                line_gap: 0.0,
                cap_height: None,
            }
        },
        (10, 20),
        4.0,
    );
    assert_eq!(estimated.icon_height_single, (2.0 * 12.0 + 20.0) / 3.0);
}
