//! Display-only row layout. Input cells remain in logical order; wide cells have
//! no separate continuation entry. Empty cells resolve as spaces. All wrapper
//! storage is allocated at construction; unicode-bidi and cosmic-text still
//! allocate internally (see the crate README and allocation measurements).
use crate::{Attrs, Direction, Engine, Glyph, GlyphRun, joining};
use alloc::{string::String, vec::Vec};
use unicode_bidi::{BidiClass, Level, ParagraphBidiInfo, bidi_class};
use unicode_segmentation::UnicodeSegmentation;

/// Whether a row needs implicit bidirectional resolution (ADR 0006 fast path).
#[must_use]
pub fn contains_rtl(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(bidi_class(c), BidiClass::R | BidiClass::AL))
}

/// One extended grapheme cluster (or erased cell), occupying one or two columns.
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
    /// Allocate all wrapper buffers. Byte cap includes a three-byte LTR mark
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

    /// Resolve one row at an LTR base, or retain identity in explicit mode.
    /// No strong RTL scalar: no unicode-bidi resolver invocation or allocation.
    /// This invalidates prior shaped output. Input contains no paragraph breaks.
    /// # Panics
    /// Panics on cap violations, widths other than 1/2, or paragraph separators.
    pub fn resolve(&mut self, cells: &[Cell<'_>], implicit: bool) {
        self.prepare(cells);
        self.used_bidi = implicit
            && cells.iter().any(|cell| {
                cell.text
                    .chars()
                    .any(|c| matches!(bidi_class(c), BidiClass::R | BidiClass::AL))
            });
        if self.used_bidi {
            let bidi = ParagraphBidiInfo::new(&self.text, Some(Level::ltr()));
            let levels = bidi.reordered_levels(0..self.text.len());
            for entry in &mut self.entries {
                assert!(entry.byte < levels.len());
                entry.level = levels.get(entry.byte).copied().unwrap_or(Level::ltr());
            }
            reorder(&self.entries, &mut self.order);
        }
        self.write_maps();
    }

    fn prepare(&mut self, cells: &[Cell<'_>]) {
        assert!(cells.len() <= usize::from(self.columns_limit));
        self.text.clear();
        self.text.push('\u{200e}');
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
            assert!(cell.text.graphemes(true).take(2).count() <= 1);
            let text = if cell.text.is_empty() { " " } else { cell.text };
            assert!(self.text.len() + text.len() <= self.bytes_limit as usize);
            self.entries.push(Entry {
                byte: self.text.len(),
                column,
                width: cell.width,
                level: Level::ltr(),
            });
            self.text.push_str(text);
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
    /// refer to internal shaping text (three-byte LTR prefix, erased cells spaces).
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
        assert!(self.text.starts_with('\u{200e}'));
        assert!(self.text.len() <= self.bytes_limit as usize);
        let plain = self.text.get(3..).unwrap_or("");
        if engine.simple_text_eligible(plain, attrs, size_px) {
            engine.shape(plain, attrs, size_px, &mut self.shaped);
            for glyph in &mut self.shaped.glyphs {
                glyph.0.start += 3;
                glyph.0.end += 3;
            }
        } else {
            engine.shape(&self.text, attrs, size_px, &mut self.shaped);
        }
        self.glyphs.clear();
        for source in self.shaped.glyphs() {
            let cluster = source.cluster();
            if cluster.start < 3 {
                continue;
            }
            let Some(entry) = self
                .entries
                .iter()
                .rev()
                .find(|e| e.byte <= cluster.start as usize)
            else {
                continue;
            };
            let (start, end, origin, extent) = glyph_group(self.shaped.glyphs(), source);
            let mut visual = u16::MAX;
            let mut right = 0;
            for covered in self
                .entries
                .iter()
                .filter(|e| e.byte >= start && e.byte < end)
            {
                let column = self
                    .logical_to_visual
                    .get(usize::from(covered.column))
                    .copied()
                    .unwrap_or(covered.column);
                visual = visual.min(column);
                right = right.max(column + u16::from(covered.width));
            }
            assert!(visual < right);
            // A right-to-left ligature narrower than its cells (lam-alef) leaves
            // spare width. Placement never changes a cursor/selection map.
            let spare = if source.direction() == Direction::RightToLeft {
                let free = f32::from(right - visual) * f32::from(cell_width_px) - extent;
                self.rtl_spare_offset(start, end, free.max(0.0))
            } else {
                0.0
            };
            let mut glyph = source.clone();
            glyph.0.x += spare - origin;
            assert!(self.glyphs.len() < self.glyphs_limit as usize);
            self.glyphs.push(AnchoredGlyph {
                glyph,
                logical_column: entry.column,
                visual_column: visual,
                direction: if entry.level.is_rtl() {
                    Direction::RightToLeft
                } else {
                    Direction::LeftToRight
                },
            });
        }
        self.glyphs.sort_unstable_by_key(|g| g.visual_column);
    }
}

impl RowLayout {
    // Put a right-to-left group's spare width on the side that does not join, so
    // a gap never reads as a word break: visual left when it connects to the
    // letter before it (on its right), visual right when it connects only to the
    // letter after it, and split in whole pixels when it connects to neither.
    // When both sides join, the left join breaks, as before.
    fn rtl_spare_offset(&self, start: usize, end: usize, free: f32) -> f32 {
        let base = |entry: &Entry| self.text.get(entry.byte..).and_then(|t| t.chars().next());
        let mut covered = self
            .entries
            .iter()
            .filter(|e| e.byte >= start && e.byte < end);
        let first = covered.next();
        let last = covered.next_back().or(first).and_then(base);
        let first = first.and_then(base);
        let previous = self
            .entries
            .iter()
            .rev()
            .find(|e| e.byte < start)
            .and_then(base);
        let next = self.entries.iter().find(|e| e.byte >= end).and_then(base);
        let joins = |a: Option<char>, b: Option<char>| matches!((a, b), (Some(a), Some(b)) if joining::joins_forward(a) && joining::joins_backward(b));
        match (joins(previous, first), joins(last, next)) {
            (false, true) => 0.0,
            (false, false) => {
                let half = free * 0.5;
                half - half % 1.0
            }
            _ => free,
        }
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
