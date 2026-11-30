//! Allocation-free cell geometry shared by the Renderer and mouse input.
//!
//! One physical cell size is rounded once from the measured advance and line
//! height (ascent + descent + line gap), with both dimensions at least one pixel.
//! The viewport origin snaps once, then all edges use integer cell multiples.
//! Identical cells tile exactly for instanced background quads, glyph atlases and
//! cell-sized box-drawing/Powerline sprites. Both absolute rectangle edges are
//! integers, so rounding both edges before subtraction remains valid.
//!
//! The Renderer multiplies its requested font size by `Geometry::glyph_scale`
//! uniformly in both axes before rasterization, fitting the measured advance to
//! the rounded cell width (the COSMIC policy). The factor must be in 0.75..=1.25.
//! Measure the original requested size, not the fitted size, when rebuilding.
//! Half the line gap sits above the ascent; the baseline offset rounds once
//! independently of the origin. Decorations round metric edges within each row.
//!
//! Rounding is nearest physical pixel, ties away from zero. Rectangles and hit
//! tests are half-open. Recreate `Geometry` from freshly measured metrics on font,
//! size, weight, stretch or scale changes and invalidate corresponding glyph and
//! sprite caches in the caller. Raster coverage/overhang need seam 6 verification.
#![no_std]
#![forbid(unsafe_code)]

/// Logical pixels, before display scaling. Signed for offsets and origins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogicalPx(pub f64);

/// Physical pixel coordinate or length.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysicalPx(pub i32);

/// Physical pixels per logical pixel, including DPI and any user display scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayScale(pub f64);

/// Zero-based cell column, or an exclusive column boundary for a selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Column(pub u16);

/// Zero-based cell row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row(pub u16);

/// Number of columns, distinct from an index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ColumnCount(pub u16);

/// Number of rows, distinct from an index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowCount(pub u16);

/// Logical viewport translation; may be negative when partially clipped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportOrigin {
    pub x: LogicalPx,
    pub y: LogicalPx,
}

/// Physical mouse position or glyph pen position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhysicalPoint {
    pub x: PhysicalPx,
    pub y: PhysicalPx,
}

/// Half-open absolute physical edges; an empty selection has equal x edges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhysicalRect {
    pub left: PhysicalPx,
    pub top: PhysicalPx,
    pub right: PhysicalPx,
    pub bottom: PhysicalPx,
}

impl PhysicalRect {
    /// Width of an ordered rectangle.
    ///
    /// # Panics
    /// Panics on reversed edges or an unrepresentable length.
    #[must_use]
    pub fn width(self) -> PhysicalPx {
        assert!(self.right >= self.left);
        assert!(i64::from(self.right.0) - i64::from(self.left.0) <= i64::from(i32::MAX));
        PhysicalPx(self.right.0 - self.left.0)
    }

    /// Height of an ordered rectangle.
    ///
    /// # Panics
    /// Panics on reversed edges or an unrepresentable length.
    #[must_use]
    pub fn height(self) -> PhysicalPx {
        assert!(self.bottom >= self.top);
        assert!(i64::from(self.bottom.0) - i64::from(self.top.0) <= i64::from(i32::MAX));
        PhysicalPx(self.bottom.0 - self.top.0)
    }
}

/// Measured at the requested font size, without a forced monospace layout width.
/// Ascent and descent are positive distances. Decoration offsets are signed,
/// positive downward from the baseline. Line gap may be zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub advance: LogicalPx,
    pub ascent: LogicalPx,
    pub descent: LogicalPx,
    pub line_gap: LogicalPx,
    pub underline_offset: LogicalPx,
    pub strikethrough_offset: LogicalPx,
    pub decoration_thickness: LogicalPx,
}

/// Bounded terminal grid dimensions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridSize {
    pub columns: ColumnCount,
    pub rows: RowCount,
}

/// Terminal cell coordinates, independent of text byte or code-unit offsets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cell {
    pub column: Column,
    pub row: Row,
}

/// Cursor thickness is physical pixels, clipped to the cell dimensions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CursorShape {
    Block,
    Bar(PhysicalPx),
    Underline(PhysicalPx),
}

/// 4096 bounds coordinate arithmetic while allowing huge grids.
pub const GRID_DIMENSION_MAX: u16 = 4096;
/// Generous font metric cap, in logical pixels (including signed offsets).
pub const FONT_METRIC_MAX: f64 = 4096.0;
/// Keeps all supported absolute physical coordinates well inside i32.
pub const ORIGIN_MAX: f64 = 1_000_000.0;
/// Supports DPI plus user zoom without unbounded coordinate products.
pub const DISPLAY_SCALE_MAX: f64 = 8.0;

/// Immutable validated configuration. Rebuild when any geometry input changes.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    metrics: FontMetrics,
    grid: GridSize,
    scale: DisplayScale,
    origin_px: PhysicalPoint,
    cell_width_px: PhysicalPx,
    cell_height_px: PhysicalPx,
    baseline_offset_px: PhysicalPx,
    glyph_scale: f64,
}

impl Geometry {
    /// Validate a new configuration; no allocation or cached global state.
    ///
    /// # Panics
    /// Panics on nonfinite metrics, nonpositive advance/ascent/thickness/scale,
    /// negative descent/gap, exceeded caps, or cells smaller than one physical
    /// pixel after rounding, or a glyph fit outside 0.75..=1.25. Decoration
    /// offsets may have either sign.
    #[must_use]
    pub fn new(
        metrics: FontMetrics,
        grid: GridSize,
        scale: DisplayScale,
        origin: ViewportOrigin,
    ) -> Self {
        for value in [
            metrics.advance,
            metrics.ascent,
            metrics.descent,
            metrics.line_gap,
            metrics.underline_offset,
            metrics.strikethrough_offset,
            metrics.decoration_thickness,
        ] {
            assert!(value.0.is_finite());
            assert!(value.0.abs() <= FONT_METRIC_MAX);
        }
        assert!(metrics.advance.0 > 0.0);
        assert!(metrics.ascent.0 > 0.0);
        assert!(metrics.descent.0 >= 0.0);
        assert!(metrics.line_gap.0 >= 0.0);
        assert!(metrics.decoration_thickness.0 > 0.0);
        assert!(grid.columns.0 > 0);
        assert!(grid.columns.0 <= GRID_DIMENSION_MAX);
        assert!(grid.rows.0 > 0);
        assert!(grid.rows.0 <= GRID_DIMENSION_MAX);
        assert!(scale.0.is_finite());
        assert!(scale.0 > 0.0);
        assert!(scale.0 <= DISPLAY_SCALE_MAX);
        for coordinate in [origin.x, origin.y] {
            assert!(coordinate.0.is_finite());
            assert!(coordinate.0.abs() <= ORIGIN_MAX);
        }
        let physical_advance = metrics.advance.0 * scale.0;
        let cell_width_px = round_physical(physical_advance);
        let cell_height_px =
            round_physical((metrics.ascent.0 + metrics.descent.0 + metrics.line_gap.0) * scale.0);
        assert!(cell_width_px.0 >= 1);
        assert!(cell_height_px.0 >= 1);
        assert!(f64::from(cell_width_px.0) <= FONT_METRIC_MAX * DISPLAY_SCALE_MAX);
        assert!(f64::from(cell_height_px.0) <= 3.0 * FONT_METRIC_MAX * DISPLAY_SCALE_MAX);
        let glyph_scale = f64::from(cell_width_px.0) / physical_advance;
        assert!((0.75..=1.25).contains(&glyph_scale));
        Self {
            metrics,
            grid,
            scale,
            origin_px: PhysicalPoint {
                x: round_physical(origin.x.0 * scale.0),
                y: round_physical(origin.y.0 * scale.0),
            },
            cell_width_px,
            cell_height_px,
            baseline_offset_px: round_physical(
                (metrics.line_gap.0 * 0.5 + metrics.ascent.0) * scale.0,
            ),
            glyph_scale,
        }
    }

    /// Uniform physical cell width for grid placement and sprite rasterization.
    #[must_use]
    pub fn cell_width_px(self) -> PhysicalPx {
        self.cell_width_px
    }

    /// Uniform physical cell height for grid placement and sprite rasterization.
    #[must_use]
    pub fn cell_height_px(self) -> PhysicalPx {
        self.cell_height_px
    }

    /// Multiply the requested font size by this factor uniformly in both axes
    /// before rasterizing glyphs, so the advance fits the physical cell width.
    /// This does not change the grid dimensions or display scale.
    #[must_use]
    pub fn glyph_scale(self) -> f64 {
        self.glyph_scale
    }

    /// Entire grid, including the snapped viewport origin.
    #[must_use]
    pub fn grid_rect(self) -> PhysicalRect {
        self.span_rect(0, self.grid.columns.0, 0, self.grid.rows.0)
    }

    /// Background rectangle for a single cell.
    ///
    /// # Panics
    /// Panics if the cell lies outside the grid.
    #[must_use]
    pub fn cell_rect(self, cell: Cell) -> PhysicalRect {
        self.assert_cell(cell);
        self.span_rect(cell.column.0, cell.column.0 + 1, cell.row.0, cell.row.0 + 1)
    }

    /// Glyph pen position, on the same physical grid as its background.
    ///
    /// # Panics
    /// Panics if the cell lies outside the grid.
    #[must_use]
    pub fn glyph_baseline(self, cell: Cell) -> PhysicalPoint {
        self.assert_cell(cell);
        PhysicalPoint {
            x: self.x_edge(cell.column.0),
            y: PhysicalPx(self.y_edge(cell.row.0).0 + self.baseline_offset_px.0),
        }
    }

    /// Cursor clipped to its cell; thickness never changes shared cell edges.
    ///
    /// # Panics
    /// Panics on an out-of-grid cell or nonpositive cursor thickness.
    #[must_use]
    pub fn cursor_rect(self, cell: Cell, shape: CursorShape) -> PhysicalRect {
        let mut rect = self.cell_rect(cell);
        match shape {
            CursorShape::Block => {}
            CursorShape::Bar(thickness) => {
                assert!(thickness.0 > 0);
                rect.right = PhysicalPx(rect.left.0 + thickness.0.min(rect.width().0));
            }
            CursorShape::Underline(thickness) => {
                assert!(thickness.0 > 0);
                rect.top = PhysicalPx(rect.bottom.0 - thickness.0.min(rect.height().0));
            }
        }
        rect
    }

    /// Font underline clipped to the cell row, at least one physical pixel tall.
    ///
    /// # Panics
    /// Panics if the cell lies outside the grid.
    #[must_use]
    pub fn underline_rect(self, cell: Cell) -> PhysicalRect {
        self.decoration_rect(cell, self.metrics.underline_offset)
    }

    /// Font strikethrough clipped to the row, at least one physical pixel tall.
    ///
    /// # Panics
    /// Panics if the cell lies outside the grid.
    #[must_use]
    pub fn strikethrough_rect(self, cell: Cell) -> PhysicalRect {
        self.decoration_rect(cell, self.metrics.strikethrough_offset)
    }

    /// A row's selection [start,end); empty spans and the final boundary are valid.
    ///
    /// # Panics
    /// Panics on reversed or out-of-grid boundaries or an out-of-grid row.
    #[must_use]
    pub fn selection_span(self, row: Row, start: Column, end: Column) -> PhysicalRect {
        assert!(row.0 < self.grid.rows.0);
        assert!(start.0 <= end.0);
        assert!(end.0 <= self.grid.columns.0);
        self.span_rect(start.0, end.0, row.0, row.0 + 1)
    }

    /// Physical mouse pixel to a cell; right and bottom outer edges are outside.
    #[must_use]
    pub fn hit_test(self, point: PhysicalPoint) -> Option<Cell> {
        let bounds = self.grid_rect();
        if point.x < bounds.left || point.x >= bounds.right {
            return None;
        }
        if point.y < bounds.top || point.y >= bounds.bottom {
            return None;
        }
        Some(Cell {
            column: Column(
                u16::try_from((point.x.0 - bounds.left.0) / self.cell_width_px.0)
                    .unwrap_or_else(|_| unreachable!()),
            ),
            row: Row(
                u16::try_from((point.y.0 - bounds.top.0) / self.cell_height_px.0)
                    .unwrap_or_else(|_| unreachable!()),
            ),
        })
    }

    fn decoration_rect(self, cell: Cell, offset: LogicalPx) -> PhysicalRect {
        let mut rect = self.cell_rect(cell);
        let start = self.baseline_offset().0 + offset.0;
        let top = (rect.top.0 + self.physical(start).0).clamp(rect.top.0, rect.bottom.0 - 1);
        let bottom = (rect.top.0 + self.physical(start + self.metrics.decoration_thickness.0).0)
            .clamp(top + 1, rect.bottom.0);
        rect.top = PhysicalPx(top);
        rect.bottom = PhysicalPx(bottom);
        rect
    }

    fn assert_cell(self, cell: Cell) {
        assert!(cell.column.0 < self.grid.columns.0);
        assert!(cell.row.0 < self.grid.rows.0);
    }

    fn baseline_offset(self) -> LogicalPx {
        LogicalPx(self.metrics.ascent.0 + self.metrics.line_gap.0 * 0.5)
    }

    fn x_edge(self, boundary: u16) -> PhysicalPx {
        assert!(boundary <= self.grid.columns.0);
        PhysicalPx(self.origin_px.x.0 + i32::from(boundary) * self.cell_width_px.0)
    }

    fn y_edge(self, boundary: u16) -> PhysicalPx {
        assert!(boundary <= self.grid.rows.0);
        PhysicalPx(self.origin_px.y.0 + i32::from(boundary) * self.cell_height_px.0)
    }

    fn span_rect(self, left: u16, right: u16, top: u16, bottom: u16) -> PhysicalRect {
        assert!(left <= right);
        assert!(top <= bottom);
        PhysicalRect {
            left: self.x_edge(left),
            right: self.x_edge(right),
            top: self.y_edge(top),
            bottom: self.y_edge(bottom),
        }
    }

    fn physical(self, logical: f64) -> PhysicalPx {
        round_physical(logical * self.scale.0)
    }
}

fn round_physical(physical: f64) -> PhysicalPx {
    assert!(physical.is_finite());
    assert!(physical.abs() < f64::from(i32::MAX));
    // no_std has no f64::round or checked float-to-integer conversion.
    // Decode binary64 and inspect the highest fractional bit, avoiding both
    // narrowing casts and loss of precision from adding 0.5 near a tie.
    // The coordinate caps keep the exponent below 31.
    let bits = physical.abs().to_bits();
    let exponent = (bits >> 52) & 0x7ff;
    if exponent < 1022 {
        return PhysicalPx(0);
    }
    if exponent == 1022 {
        return PhysicalPx(if physical < 0.0 { -1 } else { 1 });
    }
    assert!(exponent < 1054);
    let significand = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    // 52 fraction bits + exponent bias 1023 = 1075. Shifting discards
    // only the fractional bits; the exponent bound proves i32 fits.
    let shift = 1075 - exponent;
    let round_up = u64::from(significand & (1 << (shift - 1)) != 0);
    let magnitude =
        i32::try_from((significand >> shift) + round_up).unwrap_or_else(|_| unreachable!());
    assert!(magnitude >= 0);
    PhysicalPx(if physical < 0.0 {
        -magnitude
    } else {
        magnitude
    })
}

pub mod input;

/// Convert a hit-tested visual cell through that row's inverse bidi map.
#[must_use]
pub fn logical_hit(
    geometry: Geometry,
    point: PhysicalPoint,
    visual_to_logical: &[u16],
) -> Option<Cell> {
    let mut cell = geometry.hit_test(point)?;
    cell.column = Column(*visual_to_logical.get(usize::from(cell.column.0))?);
    Some(cell)
}

pub mod action_list;
pub mod bindings;
pub mod config;
pub mod config_edit;
pub mod config_template;
pub mod confirm_close;
pub mod cursor_config;
pub mod env;
pub mod inspector;
pub mod interaction;

pub mod win32_input;

pub mod colors;

pub mod font_config;
pub mod font_size;
pub mod link;
pub mod mark_mode;
pub mod path_link;
pub mod surface_actions;
pub mod url;

pub mod doc_text;
pub mod inspector_events;
pub mod inspector_view;
pub mod keybind_editor;
pub mod settings_category;
pub mod settings_editor;

pub mod tool_layout;

pub mod ipc;

pub mod tab_strip;

pub mod caption;

pub mod caret;

pub mod app_menu;
pub mod command_ids;
/// Find bar text (`start_search`).
pub mod find;

pub mod card;

pub mod menu_icon;

pub mod shield;

pub mod surface_title;

pub mod manual_title;

pub mod shell_integration;

pub mod column_resize;

pub mod app_state;

pub mod default_terminal;

pub mod drop_paths;
pub mod launch;
pub mod profile_detect;
pub mod profile_editor;
pub mod profile_menu;
pub mod profiles;
pub mod wt_fragments;

pub mod notifications;
pub mod number;

pub mod progress;

pub mod quick_terminal;

pub mod toast;

pub mod command_finish;
pub mod crash_report;
pub mod desktop_notifications;
pub mod dpi;
pub mod resize_overlay;
pub mod rich_copy;
pub mod scrollback;
pub mod scrollbar;
pub mod session;
pub mod sort;
pub mod split_tree;
pub mod splits;
pub mod ssh;
pub mod ssh_cache;
pub mod taskbar_tabs;
pub mod terminal_options;
pub mod theme_picker;
pub mod theme_preview;
pub mod themes;
pub mod trace_log;
pub mod version_report;
pub mod window_config;
pub mod window_theme;
