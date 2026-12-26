//! Display-only row layout. Input cells remain in logical order; wide cells have
//! no separate continuation entry. Empty cells resolve as spaces. All wrapper
//! storage is allocated at construction; unicode-bidi and cosmic-text still
//! allocate internally (see the crate README and allocation measurements).
use crate::{Attrs, Direction, Engine, Glyph, GlyphRun, joining};
use alloc::{string::String, vec::Vec};
use unicode_bidi::{
    BidiClass, BidiDataSource, HardcodedBidiData, Level, ParagraphBidiInfo, bidi_class,
};

/// Whether a row needs implicit bidirectional resolution (ADR 0006 fast path).
#[must_use]
pub fn contains_rtl(text: &str) -> bool {
    classify(text).rtl
}

/// Strong classes used by paragraph policy and the resolver.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Classes {
    pub rtl: bool,
    pub ltr: bool,
}

struct TerminalData;
impl BidiDataSource for TerminalData {
    fn bidi_class(&self, c: char) -> BidiClass {
        if ('\u{2500}'..='\u{259f}').contains(&c) {
            BidiClass::L
        } else {
            HardcodedBidiData.bidi_class(c)
        }
    }
}

/// Classify terminal text, treating Unicode borders and blocks as strong L.
#[must_use]
pub fn classify(text: &str) -> Classes {
    let mut classes = Classes::default();
    for c in text.chars() {
        match TerminalData.bidi_class(c) {
            BidiClass::L => classes.ltr = true,
            BidiClass::R | BidiClass::AL => classes.rtl = true,
            _ => {}
        }
    }
    classes
}

/// Paragraph direction supplied by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Base {
    #[default]
    Ltr,
    Rtl,
}

/// User override for paragraph base selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaseSetting {
    #[default]
    Auto,
    Ltr,
    Rtl,
}

/// Select a base from the visible soft-wrap chain. Alternate-screen coordinates
/// belong to the application and always retain an LTR base.
#[must_use]
pub fn paragraph_base(
    rows: impl Iterator<Item = Classes>,
    alternate: bool,
    setting: BaseSetting,
) -> Base {
    if alternate {
        return Base::Ltr;
    }
    match setting {
        BaseSetting::Ltr => Base::Ltr,
        BaseSetting::Rtl => Base::Rtl,
        BaseSetting::Auto => {
            let mut classes = Classes::default();
            for row in rows {
                classes.rtl |= row.rtl;
                classes.ltr |= row.ltr;
            }
            if classes.rtl && !classes.ltr {
                Base::Rtl
            } else {
                Base::Ltr
            }
        }
    }
}

/// Display ordering, independent of shaping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Explicit,
    Implicit(Base),
}

/// One edge cell from each soft-wrap-linked neighbour, used only for shaping.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context<'a> {
    pub before: Option<&'a str>,
    pub after: Option<&'a str>,
}

/// Text from one terminal cell, occupying one or two columns.
///
/// The VT grid supplies cell boundaries. A cell can include zero-width
/// directional controls alongside its visible grapheme.
#[derive(Clone, Copy, Debug)]
pub struct Cell<'a> {
    pub text: &'a str,
    pub width: u8,
}

/// Glyph with x relative to its visual cell, preserving intra-cluster placement.
/// Multi-cell ligatures anchor at the leftmost visual column they cover.
#[derive(Clone, Debug)]
pub struct AnchoredGlyph {
    pub glyph: Glyph,
    pub logical_column: u16,
    pub visual_column: u16,
    pub direction: Direction,
}

// A kashida span (from, to), relative to a group's left edge, and the kashida
// glyph id and advance in pixels that fill it.
type Stretch = ((f32, f32), (u16, f32));

#[derive(Clone, Copy, Debug)]
struct Entry {
    byte: usize,
    column: u16,
    width: u8,
    level: Level,
}

/// Caller-owned capped maps, glyph output and reusable row scratch.
#[derive(Debug)]
pub struct RowLayout {
    text: String,
    shape_end: usize,
    row_start: usize,
    row_end: usize,
    context_before: Option<char>,
    context_after: Option<char>,
    entries: Vec<Entry>,
    order: Vec<usize>,
    logical_to_visual: Vec<u16>,
    visual_to_logical: Vec<u16>,
    directions: Vec<Direction>,
    glyphs: Vec<AnchoredGlyph>,
    shaped: GlyphRun,
    columns_limit: u16,
    bytes_limit: u32,
    glyphs_limit: u32,
    used_bidi: bool,
}

impl RowLayout {
    /// Allocate all wrapper buffers. Byte cap includes a three-byte direction mark
    /// used to force cosmic-text's paragraph base without changing the VT text.
    /// # Panics
    /// Panics for zero caps or a byte cap below four.
    #[must_use]
    pub fn new(columns: u16, bytes: u32, glyphs: u32) -> Self {
        assert!(columns > 0);
        assert!(bytes >= 4);
        assert!(glyphs > 0);
        Self {
            text: String::with_capacity(bytes as usize),
            shape_end: 3,
            row_start: 3,
            row_end: 3,
            context_before: None,
            context_after: None,
            entries: Vec::with_capacity(usize::from(columns)),
            order: Vec::with_capacity(usize::from(columns)),
            logical_to_visual: Vec::with_capacity(usize::from(columns)),
            visual_to_logical: Vec::with_capacity(usize::from(columns)),
            directions: Vec::with_capacity(usize::from(columns)),
            glyphs: Vec::with_capacity(glyphs as usize),
            shaped: GlyphRun::new(glyphs),
            columns_limit: columns,
            bytes_limit: bytes,
            glyphs_limit: glyphs,
            used_bidi: false,
        }
    }

    #[must_use]
    pub fn logical_to_visual(&self) -> &[u16] {
        &self.logical_to_visual
    }
    #[must_use]
    pub fn visual_to_logical(&self) -> &[u16] {
        &self.visual_to_logical
    }
    /// Direction per logical column, including the trailing column of wide cells.
    #[must_use]
    pub fn directions(&self) -> &[Direction] {
        &self.directions
    }
    #[must_use]
    pub fn glyphs(&self) -> &[AnchoredGlyph] {
        &self.glyphs
    }
    #[must_use]
    pub const fn used_bidi(&self) -> bool {
        self.used_bidi
    }

    /// Resolve one row at the supplied base, or retain identity in explicit mode.
    /// No strong RTL scalar at LTR base: no resolver invocation or allocation.
    /// This invalidates prior shaped output. Input contains no paragraph breaks.
    /// # Panics
    /// Panics on cap violations, widths other than 1/2, or paragraph separators.
    pub fn resolve(&mut self, cells: &[Cell<'_>], mode: Mode, context: Context<'_>) {
        let base = match mode {
            Mode::Implicit(base) => base,
            Mode::Explicit => Base::Ltr,
        };
        self.prepare(cells, base);
        self.used_bidi = matches!(mode, Mode::Implicit(_))
            && (base == Base::Rtl || cells.iter().any(|cell| contains_rtl(cell.text)));
        if self.used_bidi {
            let bidi = ParagraphBidiInfo::new_with_data_source(
                &TerminalData,
                &self.text,
                Some(if base == Base::Rtl {
                    Level::rtl()
                } else {
                    Level::ltr()
                }),
            );
            let levels = bidi.reordered_levels(0..self.text.len());
            for entry in &mut self.entries {
                assert!(entry.byte < levels.len());
                entry.level = levels.get(entry.byte).copied().unwrap_or(Level::ltr());
            }
            reorder(&self.entries, &mut self.order);
        }
        self.write_maps();
        self.prepare_context(context);
    }

    fn prepare(&mut self, cells: &[Cell<'_>], base: Base) {
        assert!(cells.len() <= usize::from(self.columns_limit));
        self.text.clear();
        self.text.push(if base == Base::Rtl {
            '\u{200f}'
        } else {
            '\u{200e}'
        });
        self.shape_end = 3;
        self.entries.clear();
        self.order.clear();
        self.glyphs.clear();
        let mut column = 0_u16;
        for (index, cell) in cells.iter().enumerate() {
            assert!((1..=2).contains(&cell.width));
            assert!(
                !cell
                    .text
                    .chars()
                    .any(|c| matches!(bidi_class(c), BidiClass::B | BidiClass::S))
            );
            let text = if cell.text.is_empty() { " " } else { cell.text };
            assert!(self.text.len() + text.len() <= self.bytes_limit as usize);
            self.entries.push(Entry {
                byte: self.text.len(),
                column,
                width: cell.width,
                level: Level::ltr(),
            });
            self.text.push_str(text);
            if !cell.text.is_empty() {
                self.shape_end = self.text.len();
            }
            self.order.push(index);
            assert!(u32::from(column) + u32::from(cell.width) <= u32::from(self.columns_limit));
            column += u16::from(cell.width);
            assert!(column <= self.columns_limit);
        }
        self.logical_to_visual.resize(usize::from(column), 0);
        self.visual_to_logical.resize(usize::from(column), 0);
        self.directions
            .resize(usize::from(column), Direction::LeftToRight);
    }

    fn prepare_context(&mut self, context: Context<'_>) {
        let before = context.before.unwrap_or("");
        let after = context.after.unwrap_or("");
        for text in [before, after] {
            assert!(text.len() <= 256);
            assert!(
                !text
                    .chars()
                    .any(|c| matches!(bidi_class(c), BidiClass::B | BidiClass::S))
            );
        }
        // A ZWNJ in the cell before the wrap ends its letter's joining.
        self.context_before = before
            .chars()
            .next()
            .filter(|_| !before.contains('\u{200c}'));
        self.context_after = after.chars().next();
        // ZWJ retains joining but prevents a lam-alef ligature spanning two rows.
        let before_ligature = before.starts_with('ل')
            && self
                .text
                .get(3..)
                .is_some_and(|t| t.starts_with(['ا', 'أ', 'إ', 'آ']));
        let after_ligature = self
            .text
            .get(..self.shape_end)
            .is_some_and(|t| t.ends_with('ل'))
            && after.starts_with(['ا', 'أ', 'إ', 'آ']);
        let prefix = before.len() + usize::from(before_ligature) * 3;
        assert!(
            self.shape_end + prefix + after.len() + usize::from(after_ligature) * 3
                <= self.bytes_limit as usize
        );
        self.text.truncate(self.shape_end);
        self.text.insert_str(3, before);
        if before_ligature {
            self.text.insert(3 + before.len(), '\u{200d}');
        }
        self.row_start = 3 + prefix;
        self.row_end = self.text.len();
        for entry in &mut self.entries {
            entry.byte += prefix;
        }
        if after_ligature {
            self.text.push('\u{200d}');
        }
        self.text.push_str(after);
        self.shape_end = self.text.len();
    }

    fn write_maps(&mut self) {
        let mut visual = 0_usize;
        for &index in &self.order {
            assert!(index < self.entries.len());
            let Some(&entry) = self.entries.get(index) else {
                assert!(index < self.entries.len());
                return;
            };
            for offset in 0..usize::from(entry.width) {
                let logical = usize::from(entry.column) + offset;
                assert!(logical < self.logical_to_visual.len());
                assert!(visual < self.visual_to_logical.len());
                if let Some(target) = self.logical_to_visual.get_mut(logical) {
                    *target = u16::try_from(visual).unwrap_or(u16::MAX);
                }
                if let Some(target) = self.visual_to_logical.get_mut(visual) {
                    *target = u16::try_from(logical).unwrap_or(u16::MAX);
                }
                if let Some(target) = self.directions.get_mut(logical) {
                    *target = if entry.level.is_rtl() {
                        Direction::RightToLeft
                    } else {
                        Direction::LeftToRight
                    };
                }
                visual += 1;
            }
        }
        assert_eq!(visual, self.logical_to_visual.len());
    }

    /// Shape the resolved logical row across cell boundaries. cosmic-text shapes
    /// each directional/script run, retaining Arabic joining and cluster offsets.
    /// Output glyph x is relative to `visual_column * cell_width_px`; byte clusters
    /// refer to internal shaping text (direction prefix and optional context).
    /// Call resolve before each changed row. Explicit mode changes placement only.
    /// # Panics
    /// Panics on invalid engine size/attributes/caps or nonpositive cell width.
    pub fn shape(
        &mut self,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
        size_px: f32,
        cell_width_px: u16,
    ) {
        assert!(cell_width_px > 0);
        assert!(self.text.starts_with(['\u{200e}', '\u{200f}']));
        assert!(self.text.len() <= self.bytes_limit as usize);
        let plain = self.text.get(3..self.shape_end).unwrap_or("");
        if engine.simple_text_eligible(plain, attrs, size_px) {
            engine.shape(plain, attrs, size_px, &mut self.shaped);
            for glyph in &mut self.shaped.glyphs {
                glyph.0.start += 3;
                glyph.0.end += 3;
            }
        } else {
            engine.shape(
                self.text.get(..self.shape_end).unwrap_or(""),
                attrs,
                size_px,
                &mut self.shaped,
            );
        }
        // Directional controls affect shaping and BiDi, but their zero-width
        // glyphs must not bind adjacent visual groups.
        self.shaped.glyphs.retain(|glyph| {
            glyph.0.start >= self.row_start
                && glyph.0.start < self.row_end
                && !self
                    .text
                    .get(glyph.0.start..glyph.0.end)
                    .is_some_and(directional_controls_only)
        });
        self.glyphs.clear();
        for source in self.shaped.glyphs() {
            let cluster = source.cluster();
            if (cluster.start as usize) < self.row_start {
                continue;
            }
            // The last cell starting at or before the cluster; `entries` is
            // in strictly increasing byte order.
            let Some(entry) = self
                .entries
                .partition_point(|e| e.byte <= cluster.start as usize)
                .checked_sub(1)
                .and_then(|index| self.entries.get(index))
            else {
                continue;
            };
            let (start, end, origin, extent) = glyph_group(self.shaped.glyphs(), source);
            let (visual, right) = self.group_columns(start, end);
            // A right-to-left ligature narrower than its cells (lam-alef) leaves
            // spare width. Placement never changes a cursor/selection map.
            let free = (f32::from(right - visual) * f32::from(cell_width_px) - extent).max(0.0);
            let (spare, stretch) = self.rtl_placement(engine, source, (start, end), extent, free);
            let direction = if entry.level.is_rtl() {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            };
            let mut glyph = source.clone();
            glyph.0.x += spare - origin;
            let anchored = AnchoredGlyph {
                glyph,
                logical_column: entry.column,
                visual_column: visual,
                direction,
            };
            push(
                &mut self.glyphs,
                self.glyphs_limit as usize,
                &anchored,
                stretch,
            );
        }
        self.glyphs.sort_unstable_by(|a, b| {
            a.visual_column
                .cmp(&b.visual_column)
                .then_with(|| b.glyph.cluster().start.cmp(&a.glyph.cluster().start))
                .then_with(|| a.glyph.advance().total_cmp(&b.glyph.advance()))
        });
    }
}

fn directional_controls_only(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(
            c,
            '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
    })
}

impl RowLayout {
    // Shapers can start a glyph cluster inside a cell, for example at a
    // directional control attached to its visible text.
    fn group_cells(&self, start: usize, end: usize) -> &[Entry] {
        let first = self
            .entries
            .partition_point(|entry| entry.byte <= start)
            .saturating_sub(1);
        let last = self.entries.partition_point(|entry| entry.byte < end);
        self.entries.get(first..last).unwrap_or_default()
    }

    // Leftmost visual column and right edge covered by the cells in `start..end`.
    fn group_columns(&self, start: usize, end: usize) -> (u16, u16) {
        let mut visual = u16::MAX;
        let mut right = 0;
        for covered in self.group_cells(start, end) {
            let column = self
                .logical_to_visual
                .get(usize::from(covered.column))
                .copied()
                .unwrap_or(covered.column);
            visual = visual.min(column);
            right = right.max(column + u16::from(covered.width));
        }
        assert!(visual < right);
        (visual, right)
    }

    // Artwork offset for `source`, plus the kashida span and glyph to draw with
    // it. The span is emitted once per group, with the group's first glyph.
    fn rtl_placement(
        &self,
        engine: &Engine,
        source: &Glyph,
        (start, end): (usize, usize),
        extent: f32,
        free: f32,
    ) -> (f32, Option<Stretch>) {
        if source.direction() != Direction::RightToLeft {
            return (0.0, None);
        }
        let kashida = if free >= 1.0 {
            engine.kashida(source)
        } else {
            None
        };
        let (spare, fill) = self.rtl_spare(start, end, extent, free, kashida.is_some());
        let first =
            self.shaped.glyphs().iter().find(|g| {
                g.0.start >= start && g.0.end <= end && g.direction() == source.direction()
            });
        match (fill, kashida, first) {
            (Some(span), Some(kashida), Some(first)) if core::ptr::eq(first, source) => {
                (spare, Some((span, kashida)))
            }
            _ => (spare, None),
        }
    }

    // Where a right-to-left group's spare width goes, so a gap never reads as a
    // word break. With a kashida (U+0640) in the font, a joined side is bridged
    // by stretching the connection, as Arabic typesetting does: the spare width is
    // filled with kashida between the artwork and the letter it joins. Without
    // one, the artwork moves against the joined side. When neither side joins,
    // the spare width splits evenly in whole pixels. Returns the artwork's offset
    // and the kashida span, both relative to the group's left edge.
    fn rtl_spare(
        &self,
        start: usize,
        end: usize,
        extent: f32,
        free: f32,
        kashida: bool,
    ) -> (f32, Option<(f32, f32)>) {
        let base = |entry: &Entry| self.text.get(entry.byte..).and_then(|t| t.chars().next());
        // The letter that may join the next cell. A ZWNJ, which stays in the cell of
        // the letter before it, ends that letter's joining.
        let forward = |entry: &Entry| {
            let next = self.entries.partition_point(|e| e.byte <= entry.byte);
            let end = self.entries.get(next).map_or(self.row_end, |e| e.byte);
            let cell = self.text.get(entry.byte..end)?;
            cell.chars().next().filter(|_| !cell.contains('\u{200c}'))
        };
        let covered = self.group_cells(start, end);
        let first_byte = covered.first().map_or(start, |entry| entry.byte);
        let first = covered.first().and_then(base);
        let last = covered.last().and_then(forward);
        let previous = match self.entries.iter().rev().find(|e| e.byte < first_byte) {
            Some(entry) => forward(entry),
            None => self.context_before,
        };
        let next = self
            .entries
            .iter()
            .find(|e| e.byte >= end && e.byte < self.row_end)
            .and_then(base)
            .or(self.context_after);
        let joins = |a: Option<char>, b: Option<char>| matches!((a, b), (Some(a), Some(b)) if joining::joins_forward(a) && joining::joins_backward(b));
        let kashida = kashida && free >= 1.0;
        match (joins(previous, first), joins(last, next)) {
            (false, false) => {
                let half = free * 0.5;
                (half - half % 1.0, None)
            }
            (true, false) if kashida => (0.0, Some((extent, extent + free))),
            (false, true) if !kashida => (0.0, None),
            (_, true) if kashida => (free, Some((0.0, free))),
            _ => (free, None),
        }
    }
}

// Push a placed glyph, then kashida glyphs (id, advance) covering `span`.
fn push(
    glyphs: &mut Vec<AnchoredGlyph>,
    limit: usize,
    anchored: &AnchoredGlyph,
    stretch: Option<Stretch>,
) {
    assert!(glyphs.len() < limit);
    glyphs.push(anchored.clone());
    let Some(((from, to), (id, advance))) = stretch else {
        return;
    };
    if advance <= 0.0 {
        return;
    }
    let mut x = from;
    while x < to - 0.001 {
        let placed = x.min((to - advance).max(from));
        assert!(glyphs.len() < limit);
        glyphs.push(AnchoredGlyph {
            glyph: anchored.glyph.substitute(id, placed, advance),
            ..anchored.clone()
        });
        x += advance;
    }
}

// UAX #9 L2, applied to cell units rather than UTF-8 bytes or individual scalars.
fn reorder(entries: &[Entry], order: &mut [usize]) {
    assert_eq!(entries.len(), order.len());
    let max = entries.iter().map(|e| e.level.number()).max().unwrap_or(0);
    let min = entries
        .iter()
        .filter(|e| e.level.is_rtl())
        .map(|e| e.level.number())
        .min()
        .unwrap_or(max + 1);
    for level in (min..=max).rev() {
        let mut start = 0;
        while start < order.len() {
            if ordered_level(entries, order, start) < level {
                start += 1;
                continue;
            }
            let mut end = start + 1;
            while end < order.len() {
                if ordered_level(entries, order, end) < level {
                    break;
                }
                end += 1;
            }
            assert!(end <= order.len());
            order.get_mut(start..end).unwrap_or(&mut []).reverse();
            start = end;
        }
    }
}

fn ordered_level(entries: &[Entry], order: &[usize], index: usize) -> u8 {
    assert!(index < order.len());
    let entry_index = order.get(index).copied().unwrap_or(usize::MAX);
    assert!(entry_index < entries.len());
    entries.get(entry_index).map_or(0, |e| e.level.number())
}

// Shaped advances, rather than bitmap overhangs, define the connected artwork.
// Touching ordinary cell advances do not group; overlapping advances and shared
// origins do. Expand to a fixed point to include every glyph of each cluster.
fn glyph_group(glyphs: &[Glyph], source: &Glyph) -> (usize, usize, f32, f32) {
    let mut start = source.0.start;
    let mut end = source.0.end;
    let mut left = source.x();
    let mut right = source.x() + source.advance();
    for _ in 0..glyphs.len() {
        let previous = (start, end);
        for glyph in glyphs {
            if glyph.direction() != source.direction() {
                continue;
            }
            let overlaps = glyph.x() < right - 0.001 && glyph.x() + glyph.advance() > left + 0.001;
            let same_cluster = glyph.0.start < end && glyph.0.end > start;
            if same_cluster || overlaps || (glyph.x() - left).abs() < 0.001 {
                start = start.min(glyph.0.start);
                end = end.max(glyph.0.end);
                left = left.min(glyph.x());
                right = right.max(glyph.x() + glyph.advance());
            }
        }
        if previous == (start, end) {
            break;
        }
    }
    (start, end, left, right - left)
}
