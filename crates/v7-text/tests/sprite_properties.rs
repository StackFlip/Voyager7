#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_text::sprite::rasterize;

#[test]
fn horizontal_runs_have_constant_coverage_across_every_cell_boundary() {
    for width in 6..=24 {
        for height in 12..=48 {
            let mut mask = vec![0; width * height];
            assert!(rasterize(
                '─',
                u16::try_from(width).unwrap(),
                u16::try_from(height).unwrap(),
                &mut mask
            ));
            assert!(mask.contains(&255));
            for row in mask.chunks_exact(width) {
                let run = row.repeat(40);
                assert!(run.iter().all(|&v| v == row[0]));
            }
        }
    }
}

#[test]
fn corners_weights_double_lines_and_half_lines_touch_only_named_edges() {
    // Independent direction expectations: left, right, top, bottom.
    let cases = [
        ('┌', [false, true, false, true]),
        ('┘', [true, false, true, false]),
        ('╔', [false, true, false, true]),
        ('╩', [true, true, true, false]),
        ('╭', [false, true, false, true]),
        ('╴', [true, false, false, false]),
        ('╽', [false, false, true, true]),
        ('╋', [true, true, true, true]),
    ];
    for width in 6..=24 {
        for height in 12..=48 {
            for (character, expected) in cases {
                let mut mask = vec![0; width * height];
                assert!(rasterize(
                    character,
                    u16::try_from(width).unwrap(),
                    u16::try_from(height).unwrap(),
                    &mut mask
                ));
                let edges = [
                    mask.chunks_exact(width).any(|r| r[0] > 0),
                    mask.chunks_exact(width).any(|r| r[width - 1] > 0),
                    mask[..width].iter().any(|&v| v > 0),
                    mask[width * (height - 1)..].iter().any(|&v| v > 0),
                ];
                assert_eq!(edges, expected, "{character} {width}x{height}");
            }
        }
    }
}

#[test]
fn powerline_covers_stem_and_leaves_opposite_corners_clear() {
    for width in 6..=24 {
        for height in 12..=48 {
            let mut mask = vec![0; width * height];
            assert!(rasterize(
                '\u{e0b0}',
                u16::try_from(width).unwrap(),
                u16::try_from(height).unwrap(),
                &mut mask
            ));
            assert!(mask.chunks_exact(width).all(|row| row[0] == 255));
            assert_eq!(mask[width - 1], 0);
            assert_eq!(mask[width * height - 1], 0);
            assert!(mask.iter().any(|&v| v > 0 && v < 255));
        }
    }
}

#[test]
fn blocks_shades_and_every_sprite_are_nonblank() {
    for (width, height) in [(6, 12), (9, 17), (12, 24), (24, 48)] {
        let mut mask = vec![0; width * height];
        for cp in (0x2500..=0x259f).chain(0xe0b0..=0xe0b3) {
            let character = char::from_u32(cp).unwrap();
            assert!(rasterize(
                character,
                u16::try_from(width).unwrap(),
                u16::try_from(height).unwrap(),
                &mut mask
            ));
            assert!(mask.iter().any(|&v| v > 0), "{character}");
        }
        for (character, coverage) in [('░', 64), ('▒', 128), ('▓', 191), ('█', 255)] {
            assert!(rasterize(
                character,
                u16::try_from(width).unwrap(),
                u16::try_from(height).unwrap(),
                &mut mask
            ));
            assert!(mask.iter().all(|&v| v == coverage));
        }
        mask.fill(255);
        assert!(!rasterize(
            'A',
            u16::try_from(width).unwrap(),
            u16::try_from(height).unwrap(),
            &mut mask
        ));
        assert!(mask.iter().all(|&v| v == 0));
    }
}

#[test]
fn every_box_drawing_character_touches_exactly_its_unicode_named_edges() {
    // Edge presence from Unicode character names, in U+2500..U+257F order.
    // Hex bits: left=1, right=2, up=4, down=8; diagonals touch all four edges.
    let expected = b"33cc33cc33ccaaaa999966665555eeeeeeeeddddddddbbbbbbbb77777777ffffffffffffffff33cc3caaa999666555eeedddbbb777fffa956fff142814283c3c";
    for width in 6_usize..=24 {
        for height in 12_usize..=48 {
            let mut mask = vec![0; width * height];
            for (offset, byte) in expected.iter().enumerate() {
                let character = char::from_u32(0x2500 + u32::try_from(offset).unwrap()).unwrap();
                assert!(rasterize(
                    character,
                    u16::try_from(width).unwrap(),
                    u16::try_from(height).unwrap(),
                    &mut mask
                ));
                let expected = char::from(*byte).to_digit(16).unwrap();
                let edges = [
                    mask.chunks_exact(width).any(|r| r[0] > 0),
                    mask.chunks_exact(width).any(|r| r[width - 1] > 0),
                    mask[..width].iter().any(|&v| v > 0),
                    mask[width * (height - 1)..].iter().any(|&v| v > 0),
                ];
                for (edge, present) in edges.iter().enumerate() {
                    assert_eq!(
                        *present,
                        expected & (1 << edge) != 0,
                        "{character} {width}x{height}, edge {edge}"
                    );
                }
            }
        }
    }
}

#[test]
fn double_corner_keeps_inner_rails_out_of_the_outer_elbow() {
    let mut mask = vec![0; 9 * 17];
    assert!(rasterize('╔', 9, 17, &mut mask));
    // At 9x17, one-pixel rails: outer elbow at (3,7), inner at (5,9).
    assert_eq!(
        &mask[7 * 9..8 * 9],
        &[0, 0, 0, 255, 255, 255, 255, 255, 255]
    );
    assert_eq!(&mask[8 * 9..9 * 9], &[0, 0, 0, 255, 0, 0, 0, 0, 0]);
    assert_eq!(&mask[9 * 9..10 * 9], &[0, 0, 0, 255, 0, 255, 255, 255, 255]);
}

#[test]
fn rounded_corners_join_light_lines_with_identical_edge_coverage() {
    for width in 6_usize..=24 {
        for height in 12_usize..=48 {
            let mut horizontal = vec![0; width * height];
            let mut vertical = horizontal.clone();
            rasterize(
                '─',
                u16::try_from(width).unwrap(),
                u16::try_from(height).unwrap(),
                &mut horizontal,
            );
            rasterize(
                '│',
                u16::try_from(width).unwrap(),
                u16::try_from(height).unwrap(),
                &mut vertical,
            );
            for (corner, right, down) in [
                ('╭', true, true),
                ('╮', false, true),
                ('╯', false, false),
                ('╰', true, false),
            ] {
                let mut mask = vec![0; width * height];
                rasterize(
                    corner,
                    u16::try_from(width).unwrap(),
                    u16::try_from(height).unwrap(),
                    &mut mask,
                );
                let column = if right { width - 1 } else { 0 };
                for y in 0..height {
                    assert_eq!(
                        mask[y * width + column],
                        horizontal[y * width + column],
                        "{corner} {width}x{height}"
                    );
                }
                let row = if down { height - 1 } else { 0 };
                assert_eq!(
                    &mask[row * width..(row + 1) * width],
                    &vertical[row * width..(row + 1) * width],
                    "{corner} {width}x{height}"
                );
            }
        }
    }
}

#[test]
fn aliased_shades_are_ordered_dither_patterns() {
    for (character, lit) in [('░', 1), ('▒', 2), ('▓', 3)] {
        let (width, height) = (8_u16, 16_u16);
        let mut mask = vec![0; usize::from(width) * usize::from(height)];
        assert!(v7_text::sprite::rasterize(
            character, width, height, &mut mask
        ));
        let mut out = vec![7; mask.len()];
        v7_text::sprite::alias(character, &mask, width, &mut out);
        assert!(out.iter().all(|v| *v == 0 || *v == 255));
        // Every 2x2 block lights the same number of pixels.
        for y in (0..usize::from(height)).step_by(2) {
            for x in (0..usize::from(width)).step_by(2) {
                let w = usize::from(width);
                let block = [
                    out[y * w + x],
                    out[y * w + x + 1],
                    out[(y + 1) * w + x],
                    out[(y + 1) * w + x + 1],
                ];
                assert_eq!(
                    block.iter().map(|v| usize::from(*v == 255)).sum::<usize>(),
                    lit,
                    "{character}"
                );
            }
        }
    }
    // The medium shade is a checkerboard.
    let mut mask = vec![0; 4];
    v7_text::sprite::rasterize('▒', 2, 2, &mut mask);
    let mut out = vec![0; 4];
    v7_text::sprite::alias('▒', &mask, 2, &mut out);
    assert_eq!(out, [255, 0, 0, 255]);
}

#[test]
fn aliased_sprites_are_binary_and_keep_their_lines() {
    for cp in (0x2500..=0x259f).chain(0xe0b0..=0xe0b3) {
        let character = char::from_u32(cp).unwrap();
        for (width, height) in [(6_u16, 12_u16), (9, 17), (24, 48)] {
            let mut mask = vec![0; usize::from(width) * usize::from(height)];
            v7_text::sprite::rasterize(character, width, height, &mut mask);
            let mut out = vec![7; mask.len()];
            v7_text::sprite::alias(character, &mask, width, &mut out);
            assert!(out.iter().all(|v| *v == 0 || *v == 255), "U+{cp:04X}");
            // Pixels that were fully covered stay lit, so straight lines and
            // blocks keep their exact cell-edge geometry.
            for (a, m) in out.iter().zip(&mask) {
                assert!(*m < 255 || *a == 255, "U+{cp:04X}");
            }
            if mask.iter().any(|v| *v >= 64) {
                assert!(out.contains(&255), "U+{cp:04X} {width}x{height} vanished");
            }
        }
    }
}

#[test]
fn medium_triangles_are_last_resort_sprites_pointing_their_way() {
    use v7_text::sprite::rasterize_fallback;
    for width in 6..=24_u16 {
        for height in 12..=48_u16 {
            let (w, h) = (usize::from(width), usize::from(height));
            for (character, direction) in [('⏴', 0), ('⏵', 1), ('⏶', 2), ('⏷', 3)] {
                let mut mask = vec![0; w * h];
                // Fonts that have these keep them: the ordinary sprite set excludes them.
                assert!(!rasterize(character, width, height, &mut mask));
                assert!(rasterize_fallback(character, width, height, &mut mask));
                assert!(mask.contains(&255), "{character} {width}x{height}");
                // Ink per column (left/right) or row (up/down), from the base to the apex.
                let ink = |i: usize| -> u32 {
                    if direction < 2 {
                        (0..h).map(|y| u32::from(mask[y * w + i])).sum()
                    } else {
                        (0..w).map(|x| u32::from(mask[i * w + x])).sum()
                    }
                };
                let lines: Vec<u32> = (0..if direction < 2 { w } else { h }).map(ink).collect();
                let first = lines.iter().position(|&v| v > 0).unwrap();
                let last = lines.iter().rposition(|&v| v > 0).unwrap();
                let (base, apex) = if direction % 2 == 1 {
                    (first, last)
                } else {
                    (last, first)
                };
                assert!(lines[base] > lines[apex], "{character} {width}x{height}");
                // Centred: the ink starts no further from one edge than the other ends.
                let total = lines.len();
                assert!(
                    first.abs_diff(total - 1 - last) <= 1,
                    "{character} {width}x{height}"
                );
            }
            let mut mask = vec![0; w * h];
            assert!(!rasterize_fallback('▶', width, height, &mut mask));
            assert!(!rasterize_fallback('─', width, height, &mut mask));
        }
    }
}
