//! A window keeps its grid when it moves to a monitor at another DPI (ADR
//! 0020), as in Ghostty and Windows Terminal: the terminal area is made again
//! from the grid at the new cell size and padding. Cells round at each DPI
//! (9.1 px at 96 is 9 px, at 144 13.65 is 14 px, not 13.5), so the
//! rectangle `WM_DPICHANGED` suggests, the old pixels scaled, can lose columns.

use v7_core::window_config::{WindowConfig, client_size, grid};
use v7_core::{
    ColumnCount, DisplayScale, FontMetrics, Geometry, GridSize, LogicalPx, RowCount, ViewportOrigin,
};

/// A font whose cell is 9 x 19 px at 96 DPI, as in the failing run.
fn cell(dpi: u16) -> (u32, u32) {
    let metrics = FontMetrics {
        advance: LogicalPx(9.1),
        ascent: LogicalPx(14.6),
        descent: LogicalPx(4.4),
        line_gap: LogicalPx(0.0),
        underline_offset: LogicalPx(1.0),
        strikethrough_offset: LogicalPx(-5.0),
        decoration_thickness: LogicalPx(1.0),
    };
    let geometry = Geometry::new(
        metrics,
        GridSize {
            columns: ColumnCount(1),
            rows: RowCount(1),
        },
        DisplayScale(f64::from(dpi) / 96.0),
        ViewportOrigin {
            x: LogicalPx(0.0),
            y: LogicalPx(0.0),
        },
    );
    (
        u32::try_from(geometry.cell_width_px().0).unwrap_or_default(),
        u32::try_from(geometry.cell_height_px().0).unwrap_or_default(),
    )
}

/// The terminal area that keeps `cells` at `dpi`, with Ghostty's default
/// 2 pt padding.
fn kept(cells: (u16, u16), dpi: u16) -> (u32, u32) {
    let padding = WindowConfig::default().padding(u32::from(dpi));
    client_size(cells, cell(dpi), padding)
}

fn fitted(size: (u32, u32), dpi: u16) -> (u16, u16) {
    let padding = WindowConfig::default().padding(u32::from(dpi));
    grid(size, cell(dpi), padding, (256, u16::MAX))
}

#[test]
fn cells_round_at_each_dpi() {
    assert_eq!(cell(96), (9, 19));
    assert_eq!(cell(120), (11, 24));
    assert_eq!(cell(144), (14, 29));
}

#[test]
fn linear_scaling_loses_columns_at_144() {
    // The bug: 60 x 16 at 96 is 544 x 308; scaled by 1.5 it is 816 x 462,
    // which holds only 57 columns of 14 px past 8 px of padding.
    let start = kept((60, 16), 96);
    assert_eq!(start, (544, 308));
    let linear = (start.0 * 3 / 2, start.1 * 3 / 2);
    assert!(fitted(linear, 144).0 < 60);
}

#[test]
fn grid_survives_96_120_144_96() {
    let cells = (60, 16);
    let start = kept(cells, 96);
    for dpi in [96, 120, 144, 192, 96] {
        let size = kept(cells, dpi);
        assert_eq!(fitted(size, dpi), cells, "at {dpi} DPI");
    }
    assert_eq!(kept(cells, 96), start);
    // The default 80 x 24 too.
    for dpi in [96, 120, 144, 96] {
        assert_eq!(fitted(kept((80, 24), dpi), dpi), (80, 24), "at {dpi} DPI");
    }
}
