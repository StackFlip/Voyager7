//! Where the hidden system caret and the IME windows go: the terminal
//! cursor's cell, in the focus window's client pixels. The Win+. emoji panel,
//! IME candidate lists and accessibility tools open there.

use crate::PhysicalRect;

/// Client rectangle `[left, top, right, bottom]` for the cursor cell.
///
/// `cell` is the cursor cell in render-surface pixels (visual column already
/// applied). It is moved inside the visible `surface` (a grid wider or taller
/// than the window, as after DECCOLM, keeps the caret at the visible edge),
/// then offset by the surface's origin in the focus window's client area.
/// `None` while the surface has no area.
#[must_use]
pub fn client_rect(
    cell: PhysicalRect,
    surface: (u32, u32),
    origin: (i32, i32),
) -> Option<[i32; 4]> {
    let (width, height) = (
        i32::try_from(surface.0).ok()?,
        i32::try_from(surface.1).ok()?,
    );
    if width <= 0 || height <= 0 {
        return None;
    }
    let span = |start: i32, end: i32, limit: i32| {
        let size = end.saturating_sub(start).clamp(1, limit);
        let start = start.clamp(0, limit - size);
        (start, start + size)
    };
    let (left, right) = span(cell.left.0, cell.right.0, width);
    let (top, bottom) = span(cell.top.0, cell.bottom.0, height);
    Some([
        left.saturating_add(origin.0),
        top.saturating_add(origin.1),
        right.saturating_add(origin.0),
        bottom.saturating_add(origin.1),
    ])
}

#[cfg(test)]
mod tests {
    use super::client_rect;
    use crate::{PhysicalPx, PhysicalRect};

    fn cell(left: i32, top: i32, right: i32, bottom: i32) -> PhysicalRect {
        PhysicalRect {
            left: PhysicalPx(left),
            top: PhysicalPx(top),
            right: PhysicalPx(right),
            bottom: PhysicalPx(bottom),
        }
    }

    #[test]
    fn offsets_the_cell_by_the_surface_origin() {
        assert_eq!(
            client_rect(cell(74, 40, 83, 60), (800, 600), (0, 31)),
            Some([74, 71, 83, 91])
        );
        assert_eq!(
            client_rect(cell(4, 4, 13, 24), (800, 600), (0, 0)),
            Some([4, 4, 13, 24])
        );
    }

    #[test]
    fn keeps_a_cell_past_the_right_or_bottom_edge_inside_the_surface() {
        // A 132-column grid in an 80-column window (DECCOLM): the cursor at
        // column 120 lies past the right edge.
        assert_eq!(
            client_rect(cell(1084, 40, 1093, 60), (724, 600), (0, 31)),
            Some([715, 71, 724, 91])
        );
        // The last row only partly visible after a shrink.
        assert_eq!(
            client_rect(cell(4, 590, 13, 610), (800, 600), (0, 0)),
            Some([4, 580, 13, 600])
        );
    }

    #[test]
    fn has_no_rect_while_the_surface_is_empty() {
        assert_eq!(client_rect(cell(4, 4, 13, 24), (0, 600), (0, 0)), None);
        assert_eq!(client_rect(cell(4, 4, 13, 24), (800, 0), (0, 0)), None);
    }

    #[test]
    fn a_cell_larger_than_the_surface_fills_it() {
        assert_eq!(
            client_rect(cell(4, 4, 13, 24), (5, 10), (2, 3)),
            Some([2, 3, 7, 13])
        );
    }
}
