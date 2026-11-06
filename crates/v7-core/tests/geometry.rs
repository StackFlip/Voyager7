use v7_core::{
    Cell, Column, ColumnCount, CursorShape, DisplayScale, FontMetrics, Geometry, GridSize,
    LogicalPx, PhysicalPoint, PhysicalPx, PhysicalRect, Row, RowCount, ViewportOrigin,
};

fn metrics(size: f64) -> FontMetrics {
    // Synthetic measured font: advance 5/8 size, ascent 3/4, descent 1/4,
    // line gap 1/8; these are logical pixels, not em values passed to geometry.
    FontMetrics {
        advance: LogicalPx(size * 0.625),
        ascent: LogicalPx(size * 0.75),
        descent: LogicalPx(size * 0.25),
        line_gap: LogicalPx(size * 0.125),
        underline_offset: LogicalPx(size * 0.125),
        strikethrough_offset: LogicalPx(-size * 0.25),
        decoration_thickness: LogicalPx(size * 0.0625),
    }
}

fn geometry(size: f64, scale: f64, x: f64, y: f64, columns: u16, rows: u16) -> Geometry {
    Geometry::new(
        metrics(size),
        GridSize {
            columns: ColumnCount(columns),
            rows: RowCount(rows),
        },
        DisplayScale(scale),
        ViewportOrigin {
            x: LogicalPx(x),
            y: LogicalPx(y),
        },
    )
}

fn cell(column: u16, row: u16) -> Cell {
    Cell {
        column: Column(column),
        row: Row(row),
    }
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> PhysicalRect {
    PhysicalRect {
        left: PhysicalPx(left),
        top: PhysicalPx(top),
        right: PhysicalPx(right),
        bottom: PhysicalPx(bottom),
    }
}

#[test]
fn absolute_edges_and_baseline_are_hand_computed() {
    let grid = geometry(12.0, 1.25, 0.5, 0.25, 80, 24);
    // round(7.5*1.25)=9, round(13.5*1.25)=17; origin snaps to (1,0).
    assert_eq!(grid.cell_rect(cell(0, 0)), rect(1, 0, 10, 17));
    assert_eq!(grid.cell_rect(cell(1, 0)), rect(10, 0, 19, 17));
    assert_eq!(grid.cell_rect(cell(2, 1)), rect(19, 17, 28, 34));
    // Baseline offset round((9+.75)*1.25)=12, independent of origin/row.
    assert_eq!(
        grid.glyph_baseline(cell(0, 0)),
        PhysicalPoint {
            x: PhysicalPx(1),
            y: PhysicalPx(12)
        }
    );
    assert_eq!(
        grid.glyph_baseline(cell(2, 1)),
        PhysicalPoint {
            x: PhysicalPx(19),
            y: PhysicalPx(29)
        }
    );
    assert_eq!(grid.grid_rect(), rect(1, 0, 721, 408));
    assert_eq!(grid.grid_rect().width(), PhysicalPx(720));
    assert_eq!(grid.cell_width_px(), PhysicalPx(9));
    assert_eq!(grid.cell_height_px(), PhysicalPx(17));
    assert!((grid.glyph_scale() - 0.96).abs() < f64::EPSILON);
}

#[test]
fn scale_spot_checks_and_negative_ties() {
    // Size 10: width 6.25, height 11.25, origin (1.75,.5).
    // Snap origin once, then add the rounded physical cell size.
    for (scale, expected) in [
        (1.0, rect(2, 1, 8, 12)),
        (1.25, rect(2, 1, 10, 15)),
        (1.5, rect(3, 1, 12, 18)),
        (1.75, rect(3, 1, 14, 21)),
        (2.0, rect(4, 1, 17, 24)),
    ] {
        assert_eq!(geometry(10.0, scale, 1.75, 0.5, 1, 1).grid_rect(), expected);
    }
    // Origin (-.5,-1.75)->(-1,-2); rounded cell is 8 by 14.
    assert_eq!(
        geometry(12.0, 1.0, -0.5, -1.75, 1, 1).grid_rect(),
        rect(-1, -2, 7, 12)
    );
}

#[test]
fn cursors_decorations_and_selection_share_edges() {
    let grid = geometry(12.0, 1.25, 0.5, 0.25, 80, 24);
    let position = cell(2, 1);
    assert_eq!(
        grid.cursor_rect(position, CursorShape::Block),
        rect(19, 17, 28, 34)
    );
    assert_eq!(
        grid.cursor_rect(position, CursorShape::Bar(PhysicalPx(2))),
        rect(19, 17, 21, 34)
    );
    assert_eq!(
        grid.cursor_rect(position, CursorShape::Underline(PhysicalPx(2))),
        rect(19, 32, 28, 34)
    );
    // Decorations round their metric edges relative to the snapped row top.
    // Underline: round(11.25*1.25)=14, round(12*1.25)=15, plus row top 17.
    assert_eq!(grid.underline_rect(position), rect(19, 31, 28, 32));
    // Strike: round(6.75*1.25)=8, round(7.5*1.25)=9, plus row top 17.
    assert_eq!(grid.strikethrough_rect(position), rect(19, 25, 28, 26));
    // Span [1,3): x=10..28, row 1 y=17..34.
    assert_eq!(
        grid.selection_span(Row(1), Column(1), Column(3)),
        rect(10, 17, 28, 34)
    );
    assert_eq!(
        grid.selection_span(Row(1), Column(80), Column(80)),
        rect(721, 17, 721, 34)
    );
}

#[test]
fn every_case_tiles_and_keeps_overlays_inside() {
    for size in [10.0, 12.0, 16.0, 20.0, 24.0] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (x, y) in [(0.5, 0.25), (0.25, 1.75), (1.75, 0.5), (-0.5, -1.75)] {
                for (columns, rows) in [(1, 1), (80, 24), (300, 100)] {
                    let grid = geometry(size, scale, x, y, columns, rows);
                    let advance = size * 0.625 * scale;
                    assert!(
                        (f64::from(grid.cell_width_px().0) - advance.round()).abs() < f64::EPSILON
                    );
                    assert!(
                        (f64::from(grid.cell_height_px().0) - (size * 1.125 * scale).round()).abs()
                            < f64::EPSILON
                    );
                    assert!(
                        (grid.glyph_scale() * advance - f64::from(grid.cell_width_px().0)).abs()
                            < 1e-12
                    );
                    check_tiling(grid, columns, rows);
                }
            }
        }
    }
}

fn check_tiling(grid: Geometry, columns: u16, rows: u16) {
    let bounds = grid.grid_rect();
    let cell_width = grid.cell_width_px().0;
    let cell_height = grid.cell_height_px().0;
    assert!((0.75..=1.25).contains(&grid.glyph_scale()));
    assert_eq!(bounds.width().0, i32::from(columns) * cell_width);
    assert_eq!(bounds.height().0, i32::from(rows) * cell_height);
    let mut width = 0;
    for column in 0..columns {
        let current = grid.cell_rect(cell(column, 0));
        assert_eq!(current.width().0, cell_width);
        assert_eq!(
            current.left.0,
            bounds.left.0 + i32::from(column) * cell_width
        );
        // Both absolute edges are already physical integers; rounding is idempotent.
        assert_eq!(
            f64::from(current.left.0).round().to_bits(),
            f64::from(current.left.0).to_bits()
        );
        assert_eq!(
            f64::from(current.right.0).round().to_bits(),
            f64::from(current.right.0).to_bits()
        );
        width += current.width().0;
        if column + 1 < columns {
            assert_eq!(current.right, grid.cell_rect(cell(column + 1, 0)).left);
        }
    }
    assert_eq!(width, bounds.width().0);
    assert_eq!(grid.cell_rect(cell(columns - 1, 0)).right, bounds.right);
    let mut height = 0;
    for row in 0..rows {
        let current = grid.cell_rect(cell(0, row));
        assert_eq!(current.height().0, cell_height);
        assert_eq!(current.top.0, bounds.top.0 + i32::from(row) * cell_height);
        assert_eq!(
            f64::from(current.top.0).round().to_bits(),
            f64::from(current.top.0).to_bits()
        );
        assert_eq!(
            f64::from(current.bottom.0).round().to_bits(),
            f64::from(current.bottom.0).to_bits()
        );
        assert_eq!(
            grid.glyph_baseline(cell(0, row)).y.0 - current.top.0,
            grid.glyph_baseline(cell(0, 0)).y.0 - bounds.top.0
        );
        height += current.height().0;
        if row + 1 < rows {
            assert_eq!(current.bottom, grid.cell_rect(cell(0, row + 1)).top);
        }
        for overlay in [
            grid.underline_rect(cell(0, row)),
            grid.strikethrough_rect(cell(0, row)),
            grid.cursor_rect(cell(0, row), CursorShape::Bar(PhysicalPx(4096))),
            grid.cursor_rect(cell(0, row), CursorShape::Underline(PhysicalPx(4096))),
        ] {
            assert!(overlay.top >= current.top);
            assert!(overlay.bottom <= current.bottom);
            assert!(overlay.left >= current.left);
            assert!(overlay.right <= current.right);
            assert!(overlay.height().0 >= 1);
        }
    }
    assert_eq!(height, bounds.height().0);
}

#[test]
fn hit_testing_uses_half_open_rounded_cells() {
    let grid = geometry(12.0, 1.25, 0.5, 0.25, 3, 2);
    // Columns [1,10),[10,19),[19,28); rows [0,17),[17,34).
    for (x, y, expected) in [
        (0, 0, None),
        (1, -1, None),
        (1, 0, Some(cell(0, 0))),
        (9, 16, Some(cell(0, 0))),
        (10, 17, Some(cell(1, 1))),
        (18, 33, Some(cell(1, 1))),
        (19, 0, Some(cell(2, 0))),
        (27, 33, Some(cell(2, 1))),
        (28, 0, None),
        (1, 34, None),
    ] {
        assert_eq!(
            grid.hit_test(PhysicalPoint {
                x: PhysicalPx(x),
                y: PhysicalPx(y)
            }),
            expected
        );
    }
}

#[test]
fn invalid_inputs_are_rejected() {
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e20] {
        assert!(std::panic::catch_unwind(|| geometry(12.0, bad, 0.0, 0.0, 1, 1)).is_err());
        assert!(std::panic::catch_unwind(|| geometry(bad, 1.0, 0.0, 0.0, 1, 1)).is_err());
    }
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e20] {
        assert!(std::panic::catch_unwind(|| geometry(12.0, 1.0, bad, 0.0, 1, 1)).is_err());
        assert!(std::panic::catch_unwind(|| geometry(12.0, 1.0, 0.0, bad, 1, 1)).is_err());
    }
    for (columns, rows) in [(0, 1), (1, 0), (4097, 1), (1, 4097)] {
        assert!(std::panic::catch_unwind(|| geometry(12.0, 1.0, 0.0, 0.0, columns, rows)).is_err());
    }
    let grid = geometry(12.0, 1.0, 0.0, 0.0, 1, 1);
    assert!(std::panic::catch_unwind(|| grid.cell_rect(cell(1, 0))).is_err());
    assert!(std::panic::catch_unwind(|| grid.cell_rect(cell(0, 1))).is_err());
    assert!(
        std::panic::catch_unwind(|| grid.cursor_rect(cell(0, 0), CursorShape::Bar(PhysicalPx(0))))
            .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| grid.selection_span(Row(0), Column(1), Column(0))).is_err()
    );
}

#[test]
fn each_metric_is_validated_and_cells_cannot_collapse() {
    for field in 0..7 {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 4097.0, -4097.0] {
            let mut font = metrics(12.0);
            match field {
                0 => font.advance = LogicalPx(bad),
                1 => font.ascent = LogicalPx(bad),
                2 => font.descent = LogicalPx(bad),
                3 => font.line_gap = LogicalPx(bad),
                4 => font.underline_offset = LogicalPx(bad),
                5 => font.strikethrough_offset = LogicalPx(bad),
                _ => font.decoration_thickness = LogicalPx(bad),
            }
            assert!(std::panic::catch_unwind(|| from_metrics(font)).is_err());
        }
    }
    for field in 0..5 {
        let mut font = metrics(12.0);
        match field {
            0 => font.advance = LogicalPx(0.0),
            1 => font.ascent = LogicalPx(0.0),
            2 => font.descent = LogicalPx(-1.0),
            3 => font.line_gap = LogicalPx(-1.0),
            _ => font.decoration_thickness = LogicalPx(0.0),
        }
        assert!(std::panic::catch_unwind(|| from_metrics(font)).is_err());
    }
    assert!(std::panic::catch_unwind(|| geometry(0.1, 1.0, 0.0, 0.0, 1, 1)).is_err());
    let mut font = metrics(12.0);
    font.ascent = LogicalPx(0.1);
    font.descent = LogicalPx(0.0);
    font.line_gap = LogicalPx(0.0);
    assert!(std::panic::catch_unwind(|| from_metrics(font)).is_err());
}

fn from_metrics(font: FontMetrics) -> Geometry {
    Geometry::new(
        font,
        GridSize {
            columns: ColumnCount(1),
            rows: RowCount(1),
        },
        DisplayScale(1.0),
        ViewportOrigin {
            x: LogicalPx(0.0),
            y: LogicalPx(0.0),
        },
    )
}

#[test]
fn extreme_decorations_clip_and_tiny_lines_remain_visible() {
    let mut font = metrics(12.0);
    // At origin 0, row [0,13.5) rounds to [0,14). Baseline=9.75.
    // Offset -4096 clips to the first pixel; +4096 to the last pixel.
    font.underline_offset = LogicalPx(4096.0);
    font.strikethrough_offset = LogicalPx(-4096.0);
    font.decoration_thickness = LogicalPx(0.01);
    let grid = from_metrics(font);
    assert_eq!(grid.underline_rect(cell(0, 0)), rect(0, 13, 8, 14));
    assert_eq!(grid.strikethrough_rect(cell(0, 0)), rect(0, 0, 8, 1));
    // Normal underline: 9.75+1.5=11.25 rounds to 11; 11.26 also
    // rounds to 11, so the minimum visible thickness gives [11,12).
    font.underline_offset = LogicalPx(1.5);
    assert_eq!(
        from_metrics(font).underline_rect(cell(0, 0)),
        rect(0, 11, 8, 12)
    );
    font.decoration_thickness = LogicalPx(4096.0);
    assert_eq!(
        from_metrics(font).underline_rect(cell(0, 0)),
        rect(0, 11, 8, 14)
    );
}

#[test]
fn capped_grid_hits_last_cell_and_reconfiguration_is_independent() {
    // Size 16: width=10, height=18. At scale 2: 20x36 pixels.
    let grid = geometry(16.0, 2.0, 0.0, 0.0, 4096, 4096);
    assert_eq!(grid.grid_rect(), rect(0, 0, 81_920, 147_456));
    assert_eq!(
        grid.hit_test(PhysicalPoint {
            x: PhysicalPx(81_919),
            y: PhysicalPx(147_455)
        }),
        Some(cell(4095, 4095))
    );
    let first = geometry(10.0, 1.0, 0.5, 0.25, 1, 1);
    // Size 24 at scale 1.5: rounded cell is 23 by 41, origin (1,0).
    assert_eq!(
        geometry(24.0, 1.5, 0.5, 0.25, 1, 1).grid_rect(),
        rect(1, 0, 24, 41)
    );
    assert_eq!(first.grid_rect(), rect(1, 0, 7, 11));
    assert_eq!(
        geometry(10.0, 1.0, 0.5, 0.25, 1, 1).grid_rect(),
        first.grid_rect()
    );
}

#[test]
fn every_cell_corner_hits_the_same_cell_across_the_matrix() {
    for size in [10.0, 12.0, 16.0, 20.0, 24.0] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (x, y) in [(0.5, 0.25), (0.25, 1.75), (1.75, 0.5), (-0.5, -1.75)] {
                let grid = geometry(size, scale, x, y, 300, 100);
                for row in 0..100 {
                    for column in 0..300 {
                        let position = cell(column, row);
                        let bounds = grid.cell_rect(position);
                        assert_eq!(
                            grid.hit_test(PhysicalPoint {
                                x: bounds.left,
                                y: bounds.top
                            }),
                            Some(position)
                        );
                        assert_eq!(
                            grid.hit_test(PhysicalPoint {
                                x: PhysicalPx(bounds.right.0 - 1),
                                y: PhysicalPx(bounds.bottom.0 - 1)
                            }),
                            Some(position)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn all_font_sizes_have_hand_computed_grid_extents() {
    // At scale 1.75: cell sizes 11x20,13x24,18x32,22x39,26x47.
    // Origin snaps to (0,3); extents add 80 widths and 24 heights.
    for (size, right, bottom) in [
        (10.0, 880, 483),
        (12.0, 1040, 579),
        (16.0, 1440, 771),
        (20.0, 1760, 939),
        (24.0, 2080, 1131),
    ] {
        assert_eq!(
            geometry(size, 1.75, 0.25, 1.75, 80, 24).grid_rect(),
            rect(0, 3, right, bottom)
        );
    }
}

#[test]
fn origin_rounding_handles_both_sides_of_half_pixel_ties() {
    // At 100% scale each origin is already in physical units. Around either
    // half-pixel tie the closer integer wins; exact ties go away from zero.
    for (origin, edge) in [
        (0.0, 0),
        (0.499_999, 0),
        (0.5, 1),
        (0.500_001, 1),
        (-0.499_999, 0),
        (-0.5, -1),
        (-0.500_001, -1),
        (999_999.5, 1_000_000),
        (-999_999.5, -1_000_000),
    ] {
        let bounds = geometry(12.0, 1.0, origin, origin, 1, 1).grid_rect();
        assert_eq!(bounds.left, PhysicalPx(edge));
        assert_eq!(bounds.top, PhysicalPx(edge));
    }
}

#[test]
fn rounding_does_not_promote_the_float_immediately_below_a_tie() {
    // The representable predecessor of 0.5 is strictly closer to zero; adding
    // 0.5 before truncation would incorrectly round that addition to exactly 1.
    for (tie, expected) in [(0.5_f64, 0), (1.5_f64, 1)] {
        let predecessor = f64::from_bits(tie.to_bits() - 1);
        assert_eq!(
            geometry(12.0, 1.0, predecessor, 0.0, 1, 1).grid_rect().left,
            PhysicalPx(expected)
        );
        assert_eq!(
            geometry(12.0, 1.0, -predecessor, 0.0, 1, 1)
                .grid_rect()
                .left,
            PhysicalPx(-expected)
        );
    }
}

#[test]
fn fractional_origins_only_translate_the_grid() {
    let base = geometry(12.0, 1.25, 0.0, 0.0, 80, 24);
    for (x, y, dx, dy) in [(0.5, 0.25, 1, 0), (-0.5, -1.75, -1, -2), (1.75, 0.5, 2, 1)] {
        let shifted = geometry(12.0, 1.25, x, y, 80, 24);
        assert_eq!(
            shifted.glyph_scale().to_bits(),
            base.glyph_scale().to_bits()
        );
        for row in 0..24 {
            for column in 0..80 {
                let original = base.cell_rect(cell(column, row));
                let moved = shifted.cell_rect(cell(column, row));
                assert_eq!(
                    moved,
                    rect(
                        original.left.0 + dx,
                        original.top.0 + dy,
                        original.right.0 + dx,
                        original.bottom.0 + dy
                    )
                );
                assert_eq!(moved.width(), base.cell_width_px());
                assert_eq!(moved.height(), base.cell_height_px());
            }
        }
    }
}

#[test]
fn glyph_fit_band_and_minimum_rounded_dimensions_are_enforced() {
    let mut font = metrics(12.0);
    font.advance = LogicalPx(0.8);
    assert_eq!(from_metrics(font).cell_width_px(), PhysicalPx(1));
    assert!((from_metrics(font).glyph_scale() - 1.25).abs() < f64::EPSILON);
    for advance in [0.1, 0.79, 1.5] {
        font.advance = LogicalPx(advance);
        assert!(std::panic::catch_unwind(|| from_metrics(font)).is_err());
    }
    font.advance = LogicalPx(1.0);
    font.ascent = LogicalPx(0.5);
    font.descent = LogicalPx(0.0);
    font.line_gap = LogicalPx(0.0);
    assert_eq!(from_metrics(font).cell_height_px(), PhysicalPx(1));
}

#[test]
fn maximum_metrics_scale_and_grid_fit_integer_coordinates() {
    let font = FontMetrics {
        advance: LogicalPx(4096.0),
        ascent: LogicalPx(4096.0),
        descent: LogicalPx(4096.0),
        line_gap: LogicalPx(4096.0),
        underline_offset: LogicalPx(4096.0),
        strikethrough_offset: LogicalPx(-4096.0),
        decoration_thickness: LogicalPx(4096.0),
    };
    let grid = Geometry::new(
        font,
        GridSize {
            columns: ColumnCount(4096),
            rows: RowCount(4096),
        },
        DisplayScale(8.0),
        ViewportOrigin {
            x: LogicalPx(-1_000_000.0),
            y: LogicalPx(1_000_000.0),
        },
    );
    assert_eq!(grid.cell_width_px(), PhysicalPx(32_768));
    assert_eq!(grid.cell_height_px(), PhysicalPx(98_304));
    assert_eq!(
        grid.grid_rect(),
        rect(-8_000_000, 8_000_000, 126_217_728, 410_653_184)
    );
    check_tiling(grid, 4096, 4096);
    assert_eq!(
        grid.hit_test(PhysicalPoint {
            x: PhysicalPx(126_217_727),
            y: PhysicalPx(410_653_183)
        }),
        Some(cell(4095, 4095))
    );
}

#[test]
fn inverse_bidi_hit_includes_padding_and_rtl_erased_cells() {
    let g = geometry(16.0, 1.0, 4.0, 4.0, 6, 2);
    // Short RTL text sits at the right: erased logical tail maps to the left.
    for map in [[0, 1, 2, 3, 4, 5], [5, 4, 3, 2, 1, 0]] {
        for (visual, logical) in map.iter().enumerate() {
            let point = PhysicalPoint {
                x: PhysicalPx(4 + i32::try_from(visual).unwrap() * 10),
                y: PhysicalPx(4),
            };
            assert_eq!(
                v7_core::logical_hit(g, point, &map),
                Some(cell(*logical, 0))
            );
        }
        assert!(
            v7_core::logical_hit(
                g,
                PhysicalPoint {
                    x: PhysicalPx(3),
                    y: PhysicalPx(4)
                },
                &map
            )
            .is_none()
        );
        assert!(
            v7_core::logical_hit(
                g,
                PhysicalPoint {
                    x: PhysicalPx(64),
                    y: PhysicalPx(4)
                },
                &map
            )
            .is_none()
        );
    }
}
