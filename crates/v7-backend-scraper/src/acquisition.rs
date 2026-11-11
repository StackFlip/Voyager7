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

#[cfg(test)]
mod tests {
    use super::retained_scroll;
    use crate::{Rect, Snapshot};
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
