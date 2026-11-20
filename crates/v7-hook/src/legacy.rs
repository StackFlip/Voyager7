//! Trusted classic-console layout for bounded ASCII writes. Native acquisition
//! validates the predicted cursor; LF alone is never used as a scroll count.
/// Bound conversion work before the next producer acquisition/credit decision.
pub const CHUNK_UNITS: usize = 4096;

/// Classify the whole API write once, before spending any native row credit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteMode {
    Native,
    ImplicitVt,
    UnicodeVt,
}
impl WriteMode {
    pub fn bytes(source: &[u8], implicit_vt: bool, utf8: impl FnOnce() -> bool) -> Self {
        if !implicit_vt {
            Self::Native
        } else if !source.is_ascii() && utf8() {
            Self::UnicodeVt
        } else {
            Self::ImplicitVt
        }
    }

    #[must_use]
    pub fn wide(source: &[u16], implicit_vt: bool) -> Self {
        if !implicit_vt {
            return Self::Native;
        }
        let (groups, rest) = source.as_chunks::<4>();
        if groups.iter().any(|&[a, b, c, d]| (a | b | c | d) > 127)
            || rest.iter().any(|&unit| unit > 127)
        {
            Self::UnicodeVt
        } else {
            Self::ImplicitVt
        }
    }
}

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
/// How the next accepted prefix reaches the listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Publish the written text itself; the listener replays it and reads nothing back.
    Stream(usize),
    /// Spend row credit; the listener reads the departing rows at its next acquisition.
    Credit(usize),
    Acquire,
    Untrusted,
    /// Transfer this write to the VT stream before any escape reaches conhost.
    Vt,
}
/// Text the listener can replay exactly: printable ASCII and the cursor controls
/// whose native effect the layout predictor already matches cell for cell.
#[must_use]
pub const fn replayable(unit: u16) -> bool {
    matches!(unit, 7 | 8 | 10 | 13 | 32..=126)
}
/// How the listener answers a producer that waits for an acquisition of `pending`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Read the shown buffer, then renew its credit.
    Capture,
    /// Nothing of this buffer is on screen: release its ledger unread.
    Release,
}
/// `shown` is the buffer the listener reads through its ledger: its own primary
/// buffer, or None while it shows a buffer some program activated (that one is
/// scraped without a ledger). Any other buffer a producer writes to (a program's
/// own `CreateConsoleScreenBuffer` before it is shown, or the primary hidden
/// behind it) is released, never left waiting.
#[must_use]
pub fn answer(pending: u64, shown: Option<u64>) -> Answer {
    if shown == Some(pending) {
        Answer::Capture
    } else {
        Answer::Release
    }
}
/// Accessed only under the session call lock. A zero-filled mapping starts invalid.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Ledger {
    layout: Layout,
    mode: u32,
    valid: u32,
    initialized: u32,
    /// One past the last buffer row the cursor may reach while streaming; zero forbids streaming.
    stream_limit: u32,
    /// Text has been published since the listener last acquired this buffer.
    streamed: u32,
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
            stream_limit: 0,
            streamed: 0,
        }
    }
    pub fn invalidate(&mut self) {
        self.valid = 0;
        self.initialized = 0;
    }
    /// The listener does not read this buffer: forget its rows without capturing them.
    /// Writes go out unpredicted until an acquisition of the shown buffer resets it.
    pub fn release(&mut self) {
        self.invalidate();
        self.initialized = 1;
        self.stream_limit = 0;
        self.streamed = 0;
    }
    /// The listener verified that every row from its viewport through `limit_row`
    /// holds only what it already knows, and can replay processed wrapped text.
    /// Reaching the last buffer row lifts the limit: later rows are created blank.
    pub fn allow_stream(&mut self, limit_row: u16) {
        if self.valid == 1 && self.mode & 0x000f == 3 {
            self.stream_limit = u32::from(limit_row) + 1;
        }
    }
    #[must_use]
    pub fn streamed(&self) -> bool {
        self.streamed == 1
    }
    /// Rows still waiting for the listener, by either route.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.valid == 1 && (self.streamed == 1 || self.layout.advanced_rows != 0)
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
        self.stream_limit = 0;
        self.streamed = 0;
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
    /// Choose the route for the next prefix. An epoch is wholly streamed or wholly
    /// credited, so the listener never has to merge replayed and read-back rows.
    #[must_use]
    pub fn route(&self, source: &[u8], mode: WriteMode) -> (Plan, Self) {
        self.route_output(source, mode)
    }
    #[must_use]
    pub fn route_wide(&self, source: &[u16], mode: WriteMode) -> (Plan, Self) {
        self.route_output(source, mode)
    }
    fn route_output<T: Copy + Eq + From<u8> + Into<u16>>(
        &self,
        source: &[T],
        mode: WriteMode,
    ) -> (Plan, Self) {
        if mode == WriteMode::UnicodeVt {
            return (self.vt_plan(), *self);
        }
        let (plan, predicted) = self.route_units(source.iter().copied().map(Into::into));
        if mode == WriteMode::ImplicitVt {
            // Streamed prefixes consist only of replayable units, which exclude ESC.
            // When credit is exhausted, retry once the earlier output is acquired.
            let prefix = match plan {
                Plan::Credit(count) => source.get(..count).unwrap_or_default(),
                Plan::Untrusted => source,
                _ => return (plan, predicted),
            };
            if prefix.contains(&T::from(27)) {
                return (self.vt_plan(), *self);
            }
        }
        (plan, predicted)
    }
    fn vt_plan(&self) -> Plan {
        if self.pending() {
            Plan::Acquire
        } else {
            Plan::Vt
        }
    }
    fn route_units(&self, source: impl Iterator<Item = u16> + Clone) -> (Plan, Self) {
        let Some(mut layout) = self.layout() else {
            return (Plan::Untrusted, *self);
        };
        let fresh = layout.advanced_rows == 0 && self.streamed == 0;
        let mut predicted = *self;
        if self.stream_limit != 0 && (fresh || self.streamed == 1) {
            let mut accepted = 0;
            for unit in source.clone().take(CHUNK_UNITS) {
                if !replayable(unit) {
                    break;
                }
                let Some(next) = layout.advanced_wide(&[unit], self.mode) else {
                    break;
                };
                if u32::from(next.row) >= self.stream_limit {
                    break;
                }
                layout = next;
                accepted += 1;
            }
            if accepted != 0 {
                predicted.layout = layout;
                predicted.streamed = 1;
                return (Plan::Stream(accepted), predicted);
            }
            if source.clone().next().is_none() {
                return (Plan::Credit(0), *self);
            }
            if !fresh {
                // Hand over what was streamed before changing route or renewing the limit.
                return (Plan::Acquire, *self);
            }
            // Not replayable, or no verified row to advance into: credit this epoch.
            predicted.stream_limit = 0;
        }
        let (prefix, credited) = predicted.plan_units(source);
        match prefix {
            Prefix::Write(count) => (Plan::Credit(count), credited),
            Prefix::Acquire => (Plan::Acquire, *self),
            // Rows already credited would be lost with the layout: acquire them first.
            Prefix::Untrusted if layout.advanced_rows != 0 => (Plan::Acquire, *self),
            Prefix::Untrusted => (Plan::Untrusted, *self),
        }
    }
    /// Commit a prefix shorter than the one planned for a streamed write.
    pub fn streamed_units(&mut self, source: impl Iterator<Item = u16>) -> bool {
        let mut layout = self.layout;
        for unit in source {
            let Some(next) = layout.advanced_wide(&[unit], self.mode) else {
                self.invalidate();
                return false;
            };
            layout = next;
        }
        if self.valid != 1 {
            return false;
        }
        self.layout = layout;
        self.streamed = 1;
        true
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
