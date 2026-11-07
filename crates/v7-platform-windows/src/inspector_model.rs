//! Pure state for cold Inspector diagnostics and bounded row updates.
use alloc::{string::String, vec::Vec};

#[derive(Debug, Default)]
pub(crate) struct Hover {
    pub point: Option<(i32, i32)>,
    pub buttons: usize,
}
impl Hover {
    pub fn event(&mut self, message: u32, word: usize, long: isize, inside: bool) {
        match message {
            0x0200 => {
                let bytes = long.to_le_bytes();
                self.point = inside.then_some((
                    i32::from(i16::from_le_bytes([bytes[0], bytes[1]])),
                    i32::from(i16::from_le_bytes([bytes[2], bytes[3]])),
                ));
                self.buttons = word & 0x13;
            }
            0x0201..=0x0208 => self.buttons = word & 0x13,
            0x02a3 => self.point = None,
            0x0215 => {
                self.point = None;
                self.buttons = 0;
            }
            _ => {}
        }
    }
}

pub(crate) type Rows = [(char, String)];
#[derive(Debug)]
pub(crate) struct Changes {
    pub removed: usize,
    pub changed: Vec<usize>,
}
pub(crate) fn changes(old: &Rows, new: &Rows, history: bool) -> Changes {
    // Histories retain at most 100 events. Preserve their overlapping suffix
    // when the bounded history drops its oldest entries.
    let removed = if history && new.get(..old.len()) != Some(old) {
        (1..old.len())
            .find(|&drop| {
                let suffix = old.get(drop..).unwrap_or_default();
                new.get(..suffix.len()) == Some(suffix)
            })
            .unwrap_or(0)
    } else {
        0
    };
    Changes {
        removed,
        changed: new
            .iter()
            .enumerate()
            .filter_map(|(index, row)| (old.get(index + removed) != Some(row)).then_some(index))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(values: &[&str]) -> Vec<(char, String)> {
        values.iter().map(|s| ('F', String::from(*s))).collect()
    }
    #[test]
    fn hover_only_tracks_client_events_and_clears_on_leave() {
        let mut hover = Hover::default();
        hover.event(0x0200, 1, 30 + (40 << 16), true);
        assert_eq!(hover.point, Some((30, 40)));
        assert_eq!(hover.buttons, 1);
        hover.event(0x02a3, 0, 0, false);
        assert_eq!(hover.point, None);
        hover.event(0x0100, 0, 0, true);
        assert_eq!(hover.point, None);
        hover.event(0x0200, 0, -1, false);
        assert_eq!(hover.point, None);
        hover.event(0x0202, 0, 0, true);
        assert_eq!(hover.buttons, 0);
    }
    #[test]
    fn sheets_change_only_differing_rows_and_histories_append() {
        let old = rows(&["heading", "hover 1", "buttons", "last click"]);
        let new = rows(&["heading", "hover 2", "buttons", "last click"]);
        assert_eq!(changes(&old, &new, false).changed, [1]);
        assert!(changes(&old, &old, false).changed.is_empty());
        assert_eq!(
            changes(&rows(&["a", "b"]), &rows(&["a", "b", "c"]), true).changed,
            [2]
        );
        assert_eq!(
            changes(&rows(&["a", "a"]), &rows(&["a", "a", "a"]), true).removed,
            0
        );
        let rolling = changes(&rows(&["a", "b", "c"]), &rows(&["b", "c", "d"]), true);
        assert_eq!(rolling.removed, 1);
        assert_eq!(rolling.changed, [2]);
        assert!(changes(&old, &[], false).changed.is_empty());
    }
}
