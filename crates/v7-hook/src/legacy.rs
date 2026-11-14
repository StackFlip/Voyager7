//! Trusted classic-console layout for bounded ASCII writes. Native acquisition
//! validates the predicted cursor; LF alone is never used as a scroll count.
/// Bound conversion work before the next producer acquisition/credit decision.
pub const CHUNK_UNITS: usize = 4096;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Layout {
    columns: u16,
    rows: u16,
    column: u16,
    row: u16,
    advanced_rows: u32,
    scrolled: u32,
}
impl Layout {
    #[must_use]
    pub fn new(columns: u16, rows: u16, column: u16, row: u16) -> Option<Self> {
        if columns == 0
            || rows == 0
            || columns > 32_767
            || rows > 32_767
            || column >= columns
            || row >= rows
        {
            return None;
        }
        Some(Self {
            columns,
            rows,
            column,
            row,
            advanced_rows: 0,
            scrolled: 0,
        })
    }
    #[must_use]
    pub fn cursor(self) -> (u16, u16) {
        (self.column, self.row)
    }
    #[must_use]
    pub fn geometry(self) -> (u16, u16) {
        (self.columns, self.rows)
    }
    #[must_use]
    pub fn advanced_rows(self) -> u32 {
        self.advanced_rows
    }
    #[must_use]
    pub fn scrolled(self) -> u32 {
        self.scrolled
    }
    /// Unsupported code-page/Unicode widths invalidate prediction without changing the caller's state.
    #[must_use]
    pub fn advanced(mut self, source: &[u8], mode: u32) -> Option<Self> {
        if source.len() > CHUNK_UNITS || mode & 2 == 0 || mode & 0x000c != 0 {
            return None;
        }
        for &unit in source {
            self.unit(u16::from(unit), mode)?;
        }
        Some(self)
    }
    #[must_use]
    pub fn advanced_wide(mut self, source: &[u16], mode: u32) -> Option<Self> {
        if source.len() > CHUNK_UNITS || mode & 2 == 0 || mode & 0x000c != 0 {
            return None;
        }
        for &unit in source {
            self.unit(unit, mode)?;
        }
        Some(self)
    }
    fn unit(&mut self, unit: u16, mode: u32) -> Option<()> {
        if unit > 127 || mode & 0x000c != 0 {
            return None;
        }
        if mode & 1 != 0 {
            match unit {
                7 => return Some(()),
                8 => {
                    self.column = self.column.saturating_sub(1);
                    return Some(());
                }
                9 => {
                    let next = (self.column | 7) + 1;
                    if next >= self.columns {
                        self.column = 0;
                        self.next_row()?;
                    } else {
                        self.column = next;
                    }
                    return Some(());
                }
                10 => {
                    self.column = 0;
                    return self.next_row();
                }
                13 => {
                    self.column = 0;
                    return Some(());
                }
                _ => {}
            }
        }
        if self.column + 1 == self.columns {
            if mode & 2 != 0 {
                self.column = 0;
                self.next_row()?;
            }
        } else {
            self.column += 1;
        }
        Some(())
    }
    fn next_row(&mut self) -> Option<()> {
        self.advanced_rows = self.advanced_rows.checked_add(1)?;
        if self.row + 1 == self.rows {
            self.scrolled = self.scrolled.checked_add(1)?;
        } else {
            self.row += 1;
        }
        Some(())
    }
}
/// Native row advances allowed between acquisitions. Leave at least one complete
/// buffer row untouched so overwritten prefix rows remain available in the old snapshot.
pub const ROW_CREDIT: u32 = 2047;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    Write(usize),
    Acquire,
    Untrusted,
}
/// Accessed only under the session call lock. A zero-filled mapping starts invalid.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Ledger {
    layout: Layout,
    mode: u32,
    valid: u32,
    initialized: u32,
}
impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}
impl Ledger {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            layout: Layout {
                columns: 0,
                rows: 0,
                column: 0,
                row: 0,
                advanced_rows: 0,
                scrolled: 0,
            },
            mode: 0,
            valid: 0,
            initialized: 0,
        }
    }
    pub fn invalidate(&mut self) {
        self.valid = 0;
        self.initialized = 0;
    }
    #[must_use]
    pub fn initialized(&self) -> bool {
        self.initialized == 1
    }
    #[must_use]
    pub fn layout(&self) -> Option<Layout> {
        (self.valid == 1).then_some(self.layout)
    }
    #[must_use]
    pub fn mode(&self) -> u32 {
        self.mode
    }
    pub fn reset(&mut self, columns: u16, rows: u16, column: u16, row: u16, mode: u32) -> bool {
        self.invalidate();
        self.initialized = 1;
        let Some(layout) = Layout::new(columns, rows, column, row) else {
            return false;
        };
        if layout.advanced(&[], mode).is_none() {
            return false;
        }
        self.layout = layout;
        self.mode = mode;
        self.valid = 1;
        true
    }
    #[must_use]
    pub fn prefix(&self, source: &[u8]) -> Prefix {
        self.plan(source).0
    }
    #[must_use]
    pub fn prefix_wide(&self, source: &[u16]) -> Prefix {
        self.plan_wide(source).0
    }
    /// Predicted ledger after the accepted prefix; commit it only if native
    /// output accepts that entire prefix. Partial writes must be rescanned.
    #[must_use]
    pub fn plan(&self, source: &[u8]) -> (Prefix, Self) {
        self.plan_units(source.iter().copied().map(u16::from))
    }
    #[must_use]
    pub fn plan_wide(&self, source: &[u16]) -> (Prefix, Self) {
        self.plan_units(source.iter().copied())
    }
    fn plan_units(&self, source: impl Iterator<Item = u16>) -> (Prefix, Self) {
        let Some(mut layout) = self.layout() else {
            return (Prefix::Untrusted, *self);
        };
        let credit = ROW_CREDIT.min(u32::from(layout.rows.saturating_sub(1)));
        let mut accepted = 0;
        let mut exhausted = false;
        for unit in source.take(CHUNK_UNITS) {
            let Some(next) = layout.advanced_wide(&[unit], self.mode) else {
                return (Prefix::Untrusted, *self);
            };
            if next.advanced_rows > credit {
                exhausted = true;
                break;
            }
            layout = next;
            accepted += 1;
        }
        let mut predicted = *self;
        predicted.layout = layout;
        (
            if accepted == 0 && exhausted {
                Prefix::Acquire
            } else {
                Prefix::Write(accepted)
            },
            predicted,
        )
    }
    pub fn accepted(&mut self, source: &[u8]) -> bool {
        self.commit(self.layout.advanced(source, self.mode))
    }
    pub fn accepted_wide(&mut self, source: &[u16]) -> bool {
        self.commit(self.layout.advanced_wide(source, self.mode))
    }
    fn commit(&mut self, layout: Option<Layout>) -> bool {
        if self.valid == 1
            && let Some(layout) = layout
        {
            let credit = ROW_CREDIT.min(u32::from(layout.rows.saturating_sub(1)));
            if layout.advanced_rows <= credit {
                self.layout = layout;
                return true;
            }
        }
        self.invalidate();
        false
    }
}
/// Departing viewport rows consist of an untouched old prefix followed by rows
/// still retained in the new native buffer. LF counts are absent from this plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct History {
    pub scroll_rows: u16,
    pub old_prefix: u16,
    pub new_start: u16,
}
impl History {
    #[must_use]
    pub fn new(old_top: u16, new_top: u16, height: u16, layout: Layout) -> Option<Self> {
        if height == 0
            || old_top.checked_add(height)? > layout.rows
            || new_top.checked_add(height)? > layout.rows
            || layout.advanced_rows > ROW_CREDIT.min(u32::from(layout.rows.saturating_sub(1)))
        {
            return None;
        }
        let start_row = u32::from(layout.row)
            .checked_add(layout.scrolled)?
            .checked_sub(layout.advanced_rows)?;
        if start_row < u32::from(old_top)
            || start_row >= u32::from(old_top + height)
            || layout.row < new_top
            || layout.row >= new_top + height
        {
            return None;
        }
        let scroll = u32::from(new_top)
            .checked_add(layout.scrolled)?
            .checked_sub(u32::from(old_top))?;
        let old_prefix = layout.scrolled.saturating_sub(u32::from(old_top));
        if scroll > layout.advanced_rows || old_prefix > u32::from(height) || old_prefix > scroll {
            return None;
        }
        Some(Self {
            scroll_rows: u16::try_from(scroll).ok()?,
            old_prefix: u16::try_from(old_prefix).ok()?,
            new_start: old_top.saturating_sub(u16::try_from(layout.scrolled).ok()?),
        })
    }
}
