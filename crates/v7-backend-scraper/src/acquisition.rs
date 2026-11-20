//! Recover scrolling from rows still retained above a saturated viewport.
use crate::Snapshot;

#[must_use]
pub fn retained_scroll(old: &Snapshot, new: &Snapshot) -> Option<u16> {
    if new.viewport.bottom + 1 != new.rows || old.viewport.rows() < 2 || old.columns != new.columns
    {
        return None;
    }
    if old.row(0) == new.row(0)
        || old
            .row(0)
            .iter()
            .all(|c| c.character == 32 || c.character == 0)
    {
        return None;
    }
    let width = usize::from(new.columns);
    for shift in 1..=new.viewport.top {
        let start = usize::from(new.viewport.top - shift) * width;
        let middle = start + width;
        if new.cells.get(start..middle) == Some(old.row(0))
            && new.cells.get(middle..middle + width) == Some(old.row(1))
        {
            return Some(shift);
        }
    }
    None
}

/// How many rows left the top of the native window between two reads that no
/// hook layout accounts for, read back from the rows conhost still retains just
/// above the new window: rows `new.viewport.top - n .. new.viewport.top`.
///
/// Conhost keeps these rows as its own history, so the terminal must too. Two
/// native motions move them there:
/// - the window moves down inside its buffer, as a cooked `ReadConsole` echoing
///   Enter does with no hook write;
/// - at the end of its buffer conhost instead shifts every row up under a fixed
///   window.
///
/// Every old row above the old cursor must be found unchanged at its new place:
/// those rows were settled when `old` was read. None when nothing departed, the
/// geometry changed, more than `limit` rows left, or the rows do not prove a
/// single motion (a shift is only accepted with a non-blank row as evidence).
#[must_use]
pub fn departed_rows(old: &Snapshot, new: &Snapshot, limit: u16) -> Option<u16> {
    if (old.columns, old.rows) != (new.columns, new.rows)
        || old.viewport.left != new.viewport.left
        || old.viewport.right != new.viewport.right
        || old.viewport.rows() != new.viewport.rows()
        || new.viewport.top < old.viewport.top
    {
        return None;
    }
    let height = old.viewport.rows();
    let settled = if old.cursor.row >= old.viewport.top && old.cursor.row <= old.viewport.bottom {
        old.cursor.row - old.viewport.top
    } else {
        height
    };
    let moved = new.viewport.top - old.viewport.top;
    // Only a window at the end of its buffer can have had its rows shifted.
    let shifts = if new.viewport.bottom + 1 == new.rows {
        height
    } else {
        0
    };
    let width = usize::from(new.columns);
    let left = usize::from(new.viewport.left);
    let columns = usize::from(new.viewport.columns());
    for shift in 0..=shifts {
        let departed = moved + shift;
        if departed == 0 {
            continue;
        }
        if departed > limit || departed > new.viewport.top {
            return None;
        }
        let mut evidence = shift == 0;
        let found = (0..settled).all(|y| {
            let row = usize::from(new.viewport.top - departed + y);
            let start = row * width + left;
            let cells = new.cells.get(start..start + columns);
            evidence |= old
                .row(y)
                .iter()
                .any(|cell| cell.character != 32 && cell.character != 0);
            cells == Some(old.row(y))
        });
        if found && evidence {
            return Some(departed);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{departed_rows, retained_scroll};
    use crate::{Rect, Snapshot};
    use alloc::format;
    /// An 8-column buffer of `rows` rows whose row `y` reads `R{y}`, with a 4-row window.
    fn numbered(rows: u16, top: u16) -> Snapshot {
        let mut snapshot = Snapshot::new(8, rows).unwrap_or_else(|_| unreachable!());
        for (y, row) in snapshot.cells.chunks_mut(8).enumerate() {
            for (cell, byte) in row.iter_mut().zip(format!("R{y}").bytes()) {
                cell.character = u16::from(byte);
            }
        }
        snapshot.viewport = Rect {
            left: 0,
            top,
            right: 7,
            bottom: top + 3,
        };
        snapshot.cursor.row = top + 3;
        snapshot
    }
    #[test]
    fn a_window_moved_down_by_a_cooked_echo_departs_its_top_rows() {
        // cmd's ReadConsole echoes Enter: conhost moves the window down one row
        // with no hook write, so no ledger predicts the row that left the top.
        let old = numbered(64, 20);
        let new = numbered(64, 21);
        assert_eq!(departed_rows(&old, &new, 2047), Some(1));
        assert_eq!(departed_rows(&old, &numbered(64, 23), 2047), Some(3));
        assert_eq!(departed_rows(&old, &old, 2047), None);
        assert_eq!(departed_rows(&old, &numbered(64, 19), 2047), None);
        assert_eq!(departed_rows(&old, &numbered(64, 23), 2), None);
    }
    #[test]
    fn rows_rewritten_before_they_departed_are_not_guessed() {
        let old = numbered(64, 20);
        let mut new = numbered(64, 21);
        new.cells[20 * 8].character = u16::from(b'X');
        assert_eq!(departed_rows(&old, &new, 2047), None);
    }
    #[test]
    fn a_saturated_buffer_shifts_its_rows_under_a_fixed_window() {
        // At the end of its buffer conhost shifts every row up instead of moving
        // the window: the departing row is the one now retained above it.
        let old = numbered(64, 60);
        let mut new = numbered(64, 60);
        new.cells.rotate_left(8);
        new.cells[63 * 8..].fill(crate::Cell::default());
        assert_eq!(departed_rows(&old, &new, 2047), Some(1));
        // Nothing moved: no history.
        assert_eq!(departed_rows(&old, &old, 2047), None);
        // A blank screen gives no evidence of a shift.
        let blank = {
            let mut blank = Snapshot::new(8, 64).unwrap_or_else(|_| unreachable!());
            blank.viewport.top = 60;
            blank.cursor.row = 63;
            blank
        };
        let mut shifted = blank.clone();
        shifted.cells[63 * 8].character = u16::from(b'x');
        assert_eq!(departed_rows(&blank, &shifted, 2047), None);
    }
    #[test]
    fn recovers_multi_screen_burst_after_buffer_saturation() {
        let mut old = Snapshot::new(8, 100).unwrap_or_else(|_| unreachable!());
        old.viewport = Rect {
            left: 0,
            top: 50,
            right: 7,
            bottom: 53,
        };
        for (y, row) in old.cells.chunks_mut(8).enumerate() {
            for cell in row {
                cell.character = u16::try_from(y + 32).unwrap_or(32);
            }
        }
        let mut new = old.clone();
        new.viewport.top = 96;
        new.viewport.bottom = 99;
        // Buffer has shifted upward by 20 while the viewport advanced 46 rows.
        for (y, row) in new.cells.chunks_mut(8).enumerate() {
            for cell in row {
                cell.character = u16::try_from(y + 52).unwrap_or(32);
            }
        }
        assert_eq!(retained_scroll(&old, &new), Some(66));
        assert_eq!(retained_scroll(&new, &new), None);
    }
}
