//! Cases worked by hand from pinned Ghostty's `src/datastruct/split_tree.zig`
//! and `src/apprt/gtk/class/split_tree.zig` (see build/fixes/splits/DESIGN.md).
use v7_core::split_tree::{
    Direction, Goto, Layout, Metrics, Panes, Rect, SPLITS_MAX, SplitTree, auto_direction,
};

const METRICS: Metrics = Metrics {
    divider: 1,
    margin: 3,
    min_width: 10,
    min_height: 10,
};

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

fn panes(tree: &SplitTree, area: Rect) -> Panes {
    let mut out = Panes::default();
    tree.layout(area, METRICS, &mut out);
    out
}

fn rects(tree: &SplitTree, area: Rect) -> Vec<(u64, Rect)> {
    panes(tree, area)
        .panes
        .iter()
        .map(|p| (p.id, p.rect))
        .collect()
}

/// 1 | (2 over 3)
fn nested() -> SplitTree {
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    assert!(tree.split(2, Direction::Down, 3));
    tree
}

#[test]
fn a_new_tree_is_one_pane_without_dividers() {
    let tree = SplitTree::new(7);
    assert_eq!(tree.leaves(), [7]);
    assert_eq!(tree.count(), 1);
    assert!(!tree.is_split());
    let out = panes(&tree, rect(0, 0, 200, 100));
    assert_eq!(out.panes.len(), 1);
    assert_eq!(out.panes[0].rect, rect(0, 0, 200, 100));
    assert!(out.dividers.is_empty());
}

#[test]
fn splitting_places_the_new_surface_on_the_named_side() {
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    assert_eq!(tree.leaves(), [1, 2]);
    assert!(tree.is_split());
    let area = rect(0, 0, 201, 100);
    assert_eq!(
        rects(&tree, area),
        [(1, rect(0, 0, 100, 100)), (2, rect(101, 0, 201, 100))]
    );
    let out = panes(&tree, area);
    assert_eq!(out.dividers.len(), 1);
    assert_eq!(out.dividers[0].rect, rect(100, 0, 101, 100));
    assert_eq!(out.dividers[0].layout, Layout::Horizontal);

    let mut left = SplitTree::new(1);
    assert!(left.split(1, Direction::Left, 2));
    assert_eq!(left.leaves(), [2, 1]);
    let mut up = SplitTree::new(1);
    assert!(up.split(1, Direction::Up, 2));
    assert_eq!(up.leaves(), [2, 1]);
    assert_eq!(
        rects(&up, rect(0, 0, 100, 101)),
        [(2, rect(0, 0, 100, 50)), (1, rect(0, 51, 100, 101))]
    );
    let mut down = SplitTree::new(1);
    assert!(down.split(1, Direction::Down, 2));
    assert_eq!(down.leaves(), [1, 2]);
}

#[test]
fn a_missing_surface_or_a_full_tab_does_not_split() {
    let mut tree = SplitTree::new(1);
    assert!(!tree.split(9, Direction::Right, 2));
    assert!(!tree.split(1, Direction::Right, 1));
    for id in 2..=u64::try_from(SPLITS_MAX).unwrap() {
        assert!(tree.split(id - 1, Direction::Right, id));
    }
    assert_eq!(tree.count(), SPLITS_MAX);
    assert!(!tree.split(1, Direction::Down, 99));
    assert_eq!(tree.count(), SPLITS_MAX);
}

#[test]
fn nested_layout_tiles_the_area_with_dividers() {
    let tree = nested();
    assert_eq!(tree.leaves(), [1, 2, 3]);
    let area = rect(0, 0, 201, 101);
    assert_eq!(
        rects(&tree, area),
        [
            (1, rect(0, 0, 100, 101)),
            (2, rect(101, 0, 201, 50)),
            (3, rect(101, 51, 201, 101)),
        ]
    );
    let out = panes(&tree, area);
    let dividers: Vec<_> = out.dividers.iter().map(|d| (d.layout, d.rect)).collect();
    assert_eq!(
        dividers,
        [
            (Layout::Horizontal, rect(100, 0, 101, 101)),
            (Layout::Vertical, rect(101, 50, 201, 51)),
        ]
    );
}

#[test]
fn previous_and_next_follow_tree_order_and_wrap() {
    let tree = nested();
    assert_eq!(tree.goto(1, Goto::Previous), Some(3));
    assert_eq!(tree.goto(1, Goto::Next), Some(2));
    assert_eq!(tree.goto(2, Goto::Next), Some(3));
    assert_eq!(tree.goto(3, Goto::Next), Some(1));
    assert_eq!(tree.goto(3, Goto::Previous), Some(2));
    // A single surface has nowhere to go.
    assert_eq!(SplitTree::new(5).goto(5, Goto::Next), None);
}

#[test]
fn spatial_goto_picks_the_nearest_top_left_corner_and_wraps() {
    let tree = nested();
    let to = |from, d| tree.goto(from, Goto::Direction(d));
    assert_eq!(to(1, Direction::Right), Some(2));
    assert_eq!(to(3, Direction::Left), Some(1));
    assert_eq!(to(3, Direction::Up), Some(2));
    assert_eq!(to(2, Direction::Down), Some(3));
    // Wrapping: up from the top right reaches the bottom right.
    assert_eq!(to(2, Direction::Up), Some(3));
    // Left from the left edge wraps to the right column's top.
    assert_eq!(to(1, Direction::Left), Some(2));
    // Down from the full-height left pane wraps to the top of the tree.
    assert_eq!(to(1, Direction::Down), Some(2));
}

#[test]
fn spatial_goto_in_a_two_by_two_grid() {
    // 1 | 3
    // 2 | 4
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Down, 2));
    assert!(tree.split(1, Direction::Right, 3));
    assert!(tree.split(2, Direction::Right, 4));
    assert_eq!(tree.leaves(), [1, 3, 2, 4]);
    let to = |from, d| tree.goto(from, Goto::Direction(d));
    assert_eq!(to(1, Direction::Right), Some(3));
    assert_eq!(to(3, Direction::Down), Some(4));
    assert_eq!(to(4, Direction::Left), Some(2));
    assert_eq!(to(2, Direction::Up), Some(1));
    assert_eq!(to(4, Direction::Right), Some(2));
    assert_eq!(to(3, Direction::Up), Some(4));
}

#[test]
fn removing_collapses_the_parent_and_focuses_previous_else_next() {
    let mut tree = nested();
    assert_eq!(tree.remove(2), Some(1));
    assert_eq!(tree.leaves(), [1, 3]);
    assert_eq!(
        rects(&tree, rect(0, 0, 201, 101)),
        [(1, rect(0, 0, 100, 101)), (3, rect(101, 0, 201, 101))]
    );
    // The leftmost surface hands focus to the next one.
    assert_eq!(tree.remove(1), Some(3));
    assert_eq!(tree.leaves(), [3]);
    assert!(!tree.is_split());
    // The last surface cannot be removed from its tree: its tab closes.
    assert_eq!(tree.remove(3), None);
    assert_eq!(tree.leaves(), [3]);
    assert_eq!(tree.remove(42), None);
}

#[test]
fn removing_keeps_the_remaining_ratios() {
    let mut tree = nested();
    // Move the vertical divider, then remove the left pane: the vertical
    // split becomes the root with its own ratio.
    assert!(tree.resize(3, Direction::Up, 30, rect(0, 0, 201, 101), METRICS));
    assert_eq!(tree.remove(1), Some(2));
    let shown = rects(&tree, rect(0, 0, 100, 101));
    assert_eq!(shown[0].0, 2);
    assert_eq!(shown[0].1.bottom, 20);
}

#[test]
fn zoom_shows_one_pane_and_layout_changes_clear_it() {
    let mut tree = nested();
    tree.zoom(Some(2));
    assert_eq!(tree.zoomed(), Some(2));
    let out = panes(&tree, rect(0, 0, 201, 101));
    assert_eq!(out.panes.len(), 1);
    assert_eq!(out.panes[0].id, 2);
    assert_eq!(out.panes[0].rect, rect(0, 0, 201, 101));
    assert!(out.dividers.is_empty());
    // Removing another surface keeps the zoom on the same surface.
    assert_eq!(tree.remove(3), Some(2));
    assert_eq!(tree.zoomed(), Some(2));
    // Removing the zoomed surface ends the zoom.
    let mut other = nested();
    other.zoom(Some(3));
    assert_eq!(other.remove(3), Some(2));
    assert_eq!(other.zoomed(), None);
    // A new split ends it too.
    let mut split = nested();
    split.zoom(Some(1));
    assert!(split.split(1, Direction::Down, 4));
    assert_eq!(split.zoomed(), None);
    // Equalize keeps it (Ghostty copies `zoomed`).
    let mut equal = nested();
    equal.zoom(Some(1));
    equal.equalize();
    assert_eq!(equal.zoomed(), Some(1));
    // Only a surface of the tree can be zoomed.
    let mut missing = nested();
    missing.zoom(Some(9));
    assert_eq!(missing.zoomed(), None);
}

#[test]
fn equalize_weighs_leaves_along_each_layout() {
    // 1 | 2 | 3 built as 1 | (2 | 3): the root gets a third.
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    assert!(tree.split(2, Direction::Right, 3));
    let area = rect(0, 0, 302, 50);
    assert_eq!(
        rects(&tree, area),
        [
            (1, rect(0, 0, 151, 50)),
            (2, rect(152, 0, 227, 50)),
            (3, rect(228, 0, 302, 50)),
        ]
    );
    tree.equalize();
    assert_eq!(
        rects(&tree, area),
        [
            (1, rect(0, 0, 100, 50)),
            (2, rect(101, 0, 201, 50)),
            (3, rect(202, 0, 302, 50)),
        ]
    );
    // A split of the other layout counts as one.
    let mut mixed = nested();
    mixed.equalize();
    assert_eq!(
        rects(&mixed, rect(0, 0, 201, 101)),
        rects(&nested(), rect(0, 0, 201, 101))
    );
}

#[test]
fn resize_moves_the_nearest_divider_of_that_layout_by_pixels() {
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    let area = rect(0, 0, 201, 100);
    // 10 px of a 201 px tree: 0.5 + 10/201 of the 200 px.
    assert!(tree.resize(1, Direction::Right, 10, area, METRICS));
    assert_eq!(rects(&tree, area)[0].1, rect(0, 0, 110, 100));
    assert!(tree.resize(2, Direction::Left, 20, area, METRICS));
    assert_eq!(rects(&tree, area)[0].1, rect(0, 0, 90, 100));
    // No vertical split: nothing to resize.
    assert!(!tree.resize(1, Direction::Down, 10, area, METRICS));
    assert!(!tree.resize(1, Direction::Right, 0, area, METRICS));
}

#[test]
fn resize_scales_by_the_split_share_of_the_tree() {
    // 1 | (2 | 3): the inner split is half the tree wide, so 10 px of the
    // tree is twice that share of the inner split.
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    assert!(tree.split(2, Direction::Right, 3));
    let area = rect(0, 0, 401, 50);
    assert!(tree.resize(3, Direction::Left, 20, area, METRICS));
    let shown = rects(&tree, area);
    assert_eq!(shown[0].1, rect(0, 0, 200, 50));
    // Inner: 200 px wide, divider 1, avail 199; ratio 0.5 - 2 * 20/401.
    assert_eq!(shown[1].1, rect(201, 0, 281, 50));
}

#[test]
fn resize_starts_from_the_ratio_shown_at_the_minimum_size() {
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    let area = rect(0, 0, 201, 100);
    // Far past the edge: the tree ratio clamps to 0, the pane to its minimum.
    assert!(tree.resize(1, Direction::Left, 400, area, METRICS));
    assert_eq!(rects(&tree, area)[0].1, rect(0, 0, 10, 100));
    // Moving back grows the pane at once, from what is shown.
    assert!(tree.resize(1, Direction::Right, 10, area, METRICS));
    assert_eq!(rects(&tree, area)[0].1, rect(0, 0, 20, 100));
}

#[test]
fn layout_keeps_every_pane_at_least_its_minimum() {
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    // Too narrow for both minimums: an even split.
    assert_eq!(
        rects(&tree, rect(0, 0, 15, 40)),
        [(1, rect(0, 0, 7, 40)), (2, rect(8, 0, 15, 40))]
    );
    // An offset area keeps its origin.
    assert_eq!(
        rects(&tree, rect(10, 20, 211, 120)),
        [(1, rect(10, 20, 110, 120)), (2, rect(111, 20, 211, 120))]
    );
}

/// Every pane and divider lies inside `area` with no negative size.
fn assert_inside(tree: &SplitTree, area: Rect) {
    let out = panes(tree, area);
    let rects = out
        .panes
        .iter()
        .map(|p| p.rect)
        .chain(out.dividers.iter().map(|d| d.rect));
    for r in rects {
        assert!(r.width() >= 0 && r.height() >= 0, "{r:?} in {area:?}");
        assert!(
            r.left >= area.left && r.right <= area.right,
            "{r:?} in {area:?}"
        );
        assert!(
            r.top >= area.top && r.bottom <= area.bottom,
            "{r:?} in {area:?}"
        );
    }
}

#[test]
fn a_minimized_or_tiny_area_lays_out_without_inverted_panes() {
    // A minimized window's client area is 0x0: Split Right there used to
    // give the new pane `left: 1, right: 0` and end the app.
    let directions = [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ];
    for direction in directions {
        let mut tree = SplitTree::new(1);
        assert!(tree.split(1, direction, 2));
        assert!(tree.split(2, direction, 3));
        assert!(tree.split(1, Direction::Down, 4));
        for (width, height) in [(0, 0), (1, 1), (0, 300), (300, 0), (2, 2), (3, 3)] {
            assert_inside(&tree, rect(0, 0, width, height));
            assert_inside(&tree, rect(10, 20, 10 + width, 20 + height));
        }
    }
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    assert_eq!(
        rects(&tree, rect(0, 0, 0, 0)),
        [(1, rect(0, 0, 0, 0)), (2, rect(0, 0, 0, 0))]
    );
}

#[test]
fn a_new_pane_is_where_the_split_would_put_it() {
    let tree = SplitTree::new(1);
    let area = rect(0, 0, 201, 100);
    assert_eq!(
        tree.new_pane(1, Direction::Right, area, METRICS),
        Some(rect(101, 0, 201, 100))
    );
    assert_eq!(
        tree.new_pane(1, Direction::Left, area, METRICS),
        Some(rect(0, 0, 100, 100))
    );
    assert_eq!(
        tree.new_pane(1, Direction::Down, rect(0, 0, 200, 101), METRICS),
        Some(rect(0, 51, 200, 101))
    );
    // Nothing changes in the tree itself.
    assert_eq!(tree.leaves(), [1]);
    // Of a split pane: half of its pane.
    let tree = nested();
    assert_eq!(
        tree.new_pane(3, Direction::Right, rect(0, 0, 403, 200), METRICS),
        Some(rect(303, 101, 403, 200))
    );
    // A zero area gives an empty pane, not an inverted one.
    assert_eq!(
        SplitTree::new(1).new_pane(1, Direction::Right, rect(0, 0, 0, 0), METRICS),
        Some(rect(0, 0, 0, 0))
    );
    // A missing surface or a full tab gives none.
    assert_eq!(tree.new_pane(9, Direction::Right, area, METRICS), None);
    let mut full = SplitTree::new(0);
    for id in 1..u64::try_from(SPLITS_MAX).unwrap() {
        assert!(full.split(id - 1, Direction::Right, id));
    }
    assert_eq!(full.new_pane(0, Direction::Right, area, METRICS), None);
}

#[test]
fn dividers_are_hit_within_the_margin_and_dragged_to_a_ratio() {
    let tree = nested();
    let area = rect(0, 0, 201, 101);
    let out = panes(&tree, area);
    // The vertical divider line is x = 100; the margin is 3 px each side.
    let hit = out.divider_at(97, 40).unwrap();
    assert_eq!(hit.layout, Layout::Horizontal);
    assert!(out.divider_at(96, 40).is_none());
    assert_eq!(out.divider_at(103, 40).unwrap().layout, Layout::Horizontal);
    // The horizontal divider of the right column.
    assert_eq!(out.divider_at(150, 52).unwrap().layout, Layout::Vertical);
    // Panes under the pointer.
    assert_eq!(out.pane_at(10, 10), Some(1));
    assert_eq!(out.pane_at(150, 10), Some(2));
    assert_eq!(out.pane_at(150, 90), Some(3));
    assert_eq!(out.pane_at(100, 10), None);
    // Dragging the vertical line to x = 60 makes the left pane 60 wide.
    let divider = *out.divider_at(100, 40).unwrap();
    let mut dragged = nested();
    dragged.drag(&divider, 60, 40, METRICS);
    assert_eq!(rects(&dragged, area)[0].1, rect(0, 0, 60, 101));
    // Past the edge it stops at the minimum.
    dragged.drag(&divider, -50, 40, METRICS);
    assert_eq!(rects(&dragged, area)[0].1, rect(0, 0, 10, 101));
}

#[test]
fn auto_splits_along_the_larger_side() {
    assert_eq!(auto_direction(200, 100), Direction::Right);
    assert_eq!(auto_direction(100, 200), Direction::Down);
    assert_eq!(auto_direction(100, 100), Direction::Down);
}

#[test]
fn generation_changes_with_every_layout_change() {
    let mut tree = SplitTree::new(1);
    let start = tree.generation();
    assert!(tree.split(1, Direction::Right, 2));
    let split = tree.generation();
    assert_ne!(split, start);
    tree.zoom(Some(1));
    assert_ne!(tree.generation(), split);
    let zoomed = tree.generation();
    // A failed operation leaves it.
    assert!(!tree.split(9, Direction::Right, 3));
    assert_eq!(tree.generation(), zoomed);
}

#[test]
fn shape_round_trips_a_nested_tree() {
    use v7_core::split_tree::Shape;
    let mut tree = SplitTree::new(1);
    assert!(tree.split(1, Direction::Right, 2));
    assert!(tree.split(2, Direction::Down, 3));
    assert!(tree.split(1, Direction::Left, 4));
    let area = rect(0, 0, 400, 300);
    assert!(tree.resize(3, Direction::Up, 40, area, METRICS));
    let (shape, leaves) = tree.shape();
    assert_eq!(leaves, tree.leaves());
    assert_eq!(shape.iter().filter(|s| **s == Shape::Leaf).count(), 4);
    // Other ids, same layout.
    let ids: Vec<u64> = leaves.iter().map(|id| id + 100).collect();
    let rebuilt = SplitTree::from_shape(&shape, &ids).unwrap();
    assert_eq!(rebuilt.leaves(), ids);
    let mut a = Panes::default();
    let mut b = Panes::default();
    tree.layout(area, METRICS, &mut a);
    rebuilt.layout(area, METRICS, &mut b);
    for (old, new) in leaves.iter().zip(&ids) {
        assert_eq!(a.rect(*old), b.rect(*new));
    }
}

#[test]
fn shape_rejects_what_is_not_one_tree() {
    use v7_core::split_tree::Shape;
    let split = Shape::Split {
        layout: Layout::Horizontal,
        ratio: 0.5,
    };
    assert!(SplitTree::from_shape(&[], &[]).is_none());
    assert!(SplitTree::from_shape(&[Shape::Leaf], &[]).is_none());
    assert!(SplitTree::from_shape(&[Shape::Leaf], &[1, 2]).is_none());
    assert!(SplitTree::from_shape(&[split, Shape::Leaf], &[1]).is_none());
    assert!(SplitTree::from_shape(&[Shape::Leaf, Shape::Leaf], &[1, 2]).is_none());
    assert!(SplitTree::from_shape(&[split, Shape::Leaf, Shape::Leaf], &[1, 1]).is_none());
    let tree = SplitTree::from_shape(&[split, Shape::Leaf, Shape::Leaf], &[7, 8]).unwrap();
    assert_eq!(tree.leaves(), vec![7, 8]);
    // A wild ratio comes back inside the tree's range.
    let odd = Shape::Split {
        layout: Layout::Vertical,
        ratio: f32::NAN,
    };
    let tree = SplitTree::from_shape(&[odd, Shape::Leaf, Shape::Leaf], &[1, 2]).unwrap();
    assert_eq!(
        tree.shape().0[0],
        Shape::Split {
            layout: Layout::Vertical,
            ratio: 0.5
        }
    );
    // More leaves than a tab holds.
    let mut shape = Vec::new();
    for _ in 0..SPLITS_MAX {
        shape.push(split);
    }
    shape.extend(std::iter::repeat_n(Shape::Leaf, SPLITS_MAX + 1));
    let ids: Vec<u64> = (0..=SPLITS_MAX as u64).collect();
    assert!(SplitTree::from_shape(&shape, &ids).is_none());
}
