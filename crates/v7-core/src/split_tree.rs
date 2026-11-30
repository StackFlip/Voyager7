//! A tab's split tree: Ghostty's `SplitTree` (pinned `src/datastruct/split_tree.zig`)
//! and the GTK runtime's use of it (`src/apprt/gtk/class/split_tree.zig`), as
//! pure functions over surface ids. The application owns the Surfaces.
//!
//! - Node 0 is the root. A split replaces the target leaf with a split node
//!   whose children are the new leaf (appended first) and the old leaf
//!   (appended last), as Ghostty orders them; that order breaks ties in
//!   spatial navigation.
//! - Removing a leaf lets its sibling take the parent's place; the nodes are
//!   rebuilt in pre-order, left subtree first.
//! - `previous`/`next` walk the leaves in order and wrap (GTK maps the
//!   actions to Ghostty's `previous_wrapped`/`next_wrapped`). Directions use
//!   Ghostty's normalized spatial grid: the nearest top-left corner on that
//!   side, wrapping across the grid.
//! - `resize_split` moves the nearest ancestor split of that orientation by a
//!   share of the whole tree, after clamping its ratio to what is shown (GTK's
//!   `clamped_to_tree`).
//!
//! Every walk uses a bounded explicit stack (no recursion, docs/guides/STYLE.md).
extern crate alloc;
use alloc::vec::Vec;

/// Surfaces per tab. Ghostty bounds a tree only by its 16-bit handles; this
/// keeps per-tab GPU memory bounded (each visible split owns an atlas).
pub const SPLITS_MAX: usize = 16;
const NODES_MAX: usize = SPLITS_MAX * 2 - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}
impl Direction {
    fn layout(self) -> Layout {
        match self {
            Self::Left | Self::Right => Layout::Horizontal,
            Self::Up | Self::Down => Layout::Vertical,
        }
    }
}
/// `Horizontal` puts its children side by side (a vertical divider line);
/// `Vertical` stacks them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Horizontal,
    Vertical,
}
/// `goto_split` targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goto {
    Previous,
    Next,
    Direction(Direction),
}
/// A half-open pixel rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    #[must_use]
    pub fn width(self) -> i32 {
        self.right - self.left
    }
    #[must_use]
    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
    #[must_use]
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}
/// Divider thickness, the drag margin on each side of it, and the smallest
/// pane, all in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub divider: u32,
    pub margin: u32,
    pub min_width: u32,
    pub min_height: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pane {
    pub id: u64,
    pub rect: Rect,
}
/// A divider line, its split node and the split's whole rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Divider {
    pub handle: u16,
    pub layout: Layout,
    pub rect: Rect,
    pub area: Rect,
}
/// A laid-out tree: visible panes in order, then dividers in pre-order.
#[derive(Clone, Debug, Default)]
pub struct Panes {
    pub panes: Vec<Pane>,
    pub dividers: Vec<Divider>,
    margin: i32,
}
impl Panes {
    /// The divider within the drag margin of `(x, y)`; the nearest line wins.
    #[must_use]
    pub fn divider_at(&self, x: i32, y: i32) -> Option<&Divider> {
        let mut best: Option<(&Divider, i32)> = None;
        for divider in &self.dividers {
            let r = divider.rect;
            let (along, across, low, high) = match divider.layout {
                Layout::Horizontal => (y >= r.top && y < r.bottom, x, r.left, r.right),
                Layout::Vertical => (x >= r.left && x < r.right, y, r.top, r.bottom),
            };
            if !along {
                continue;
            }
            let distance = if across < low {
                low - across
            } else if across >= high {
                across - high + 1
            } else {
                0
            };
            if distance > self.margin {
                continue;
            }
            if best.is_none_or(|(_, d)| distance < d) {
                best = Some((divider, distance));
            }
        }
        best.map(|(divider, _)| divider)
    }
    /// The surface whose pane contains `(x, y)`.
    #[must_use]
    pub fn pane_at(&self, x: i32, y: i32) -> Option<u64> {
        self.panes
            .iter()
            .find(|p| p.rect.contains(x, y))
            .map(|p| p.id)
    }
    /// The pane of surface `id`.
    #[must_use]
    pub fn rect(&self, id: u64) -> Option<Rect> {
        self.panes.iter().find(|p| p.id == id).map(|p| p.rect)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Node {
    Leaf(u64),
    Split {
        layout: Layout,
        ratio: f32,
        left: u16,
        right: u16,
    },
}
/// One tab's split tree.
#[derive(Clone, Debug)]
pub struct SplitTree {
    nodes: Vec<Node>,
    zoomed: Option<u16>,
    /// Changes with every change to the layout, for caching panes.
    generation: u64,
}
/// `new_split:auto`: right when the focused pane is wider than tall, else
/// down (`Surface.zig`).
#[must_use]
pub fn auto_direction(width: u32, height: u32) -> Direction {
    if width > height {
        Direction::Right
    } else {
        Direction::Down
    }
}
/// A normalized spatial slot: x, y, width, height.
type Slot = [f32; 4];
impl SplitTree {
    #[must_use]
    pub fn new(id: u64) -> Self {
        let mut nodes = Vec::with_capacity(NODES_MAX);
        nodes.push(Node::Leaf(id));
        Self {
            nodes,
            zoomed: None,
            generation: 0,
        }
    }
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }
    fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
    fn node(&self, handle: u16) -> Option<Node> {
        self.nodes.get(usize::from(handle)).copied()
    }
    fn handle(&self, id: u64) -> Option<u16> {
        let index = self.nodes.iter().position(|n| *n == Node::Leaf(id))?;
        u16::try_from(index).ok()
    }
    /// Nodes in pre-order, left subtree first.
    fn preorder(&self) -> Vec<u16> {
        let mut order = Vec::with_capacity(self.nodes.len());
        let mut stack = Vec::with_capacity(self.nodes.len());
        stack.push(0_u16);
        while let Some(handle) = stack.pop() {
            assert!(order.len() < self.nodes.len());
            order.push(handle);
            if let Some(Node::Split { left, right, .. }) = self.node(handle) {
                stack.push(right);
                stack.push(left);
            }
        }
        order
    }
    /// The surfaces from left to right (top to bottom).
    #[must_use]
    pub fn leaves(&self) -> Vec<u64> {
        self.preorder()
            .into_iter()
            .filter_map(|h| match self.node(h) {
                Some(Node::Leaf(id)) => Some(id),
                _ => None,
            })
            .collect()
    }
    #[must_use]
    pub fn count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| matches!(n, Node::Leaf(_)))
            .count()
    }
    #[must_use]
    pub fn contains(&self, id: u64) -> bool {
        self.handle(id).is_some()
    }
    /// More than one surface (GTK's `is-split`).
    #[must_use]
    pub fn is_split(&self) -> bool {
        self.nodes.len() > 1
    }
    #[must_use]
    pub fn zoomed(&self) -> Option<u64> {
        match self.node(self.zoomed?) {
            Some(Node::Leaf(id)) => Some(id),
            _ => None,
        }
    }
    /// Zoom a surface of this tree, or unzoom with None.
    pub fn zoom(&mut self, id: Option<u64>) {
        let handle = match id {
            Some(id) => match self.handle(id) {
                Some(handle) => Some(handle),
                None => return,
            },
            None => None,
        };
        if handle != self.zoomed {
            self.zoomed = handle;
            self.changed();
        }
    }
    /// Split surface `at` and put `new` on `direction`'s side, half each.
    /// False when `at` is missing, `new` is present or the tab is full.
    /// # Panics
    /// If the node cap is broken, which the leaf cap prevents.
    pub fn split(&mut self, at: u64, direction: Direction, new: u64) -> bool {
        if self.count() >= SPLITS_MAX || self.contains(new) {
            return false;
        }
        let Some(handle) = self.handle(at) else {
            return false;
        };
        let (Ok(inserted), Ok(moved)) = (
            u16::try_from(self.nodes.len()),
            u16::try_from(self.nodes.len() + 1),
        ) else {
            return false;
        };
        let first = matches!(direction, Direction::Left | Direction::Up);
        self.nodes.push(Node::Leaf(new));
        self.nodes.push(Node::Leaf(at));
        let Some(slot) = self.nodes.get_mut(usize::from(handle)) else {
            return false;
        };
        *slot = Node::Split {
            layout: direction.layout(),
            ratio: 0.5,
            left: if first { inserted } else { moved },
            right: if first { moved } else { inserted },
        };
        assert!(self.nodes.len() <= NODES_MAX);
        self.zoomed = None;
        self.changed();
        true
    }
}
impl SplitTree {
    /// Remove surface `id`; returns the surface to focus next (the previous
    /// one, else the next). None, with no change, for a missing surface or
    /// the last one (closing it closes the tab).
    /// # Panics
    /// If the tree has a cycle, which no operation creates.
    pub fn remove(&mut self, id: u64) -> Option<u64> {
        let target = self.handle(id)?;
        let leaves = self.leaves();
        let index = leaves.iter().position(|l| *l == id)?;
        let focus = if index > 0 {
            leaves.get(index - 1)
        } else {
            leaves.get(index + 1)
        };
        let focus = *focus?;
        // The node that stands for `handle` once `target` is gone: a split
        // with `target` as a child is replaced by the other child.
        let effective = |handle: u16| match self.node(handle) {
            Some(Node::Split { left, right, .. }) if left == target => right,
            Some(Node::Split { left, right, .. }) if right == target => left,
            _ => handle,
        };
        let mut order: Vec<u16> = Vec::with_capacity(self.nodes.len());
        let mut stack = Vec::with_capacity(self.nodes.len());
        stack.push(effective(0));
        while let Some(handle) = stack.pop() {
            assert!(order.len() < self.nodes.len());
            order.push(handle);
            if let Some(Node::Split { left, right, .. }) = self.node(handle) {
                stack.push(effective(right));
                stack.push(effective(left));
            }
        }
        let new_index = |old: u16| {
            order
                .iter()
                .position(|h| *h == old)
                .and_then(|i| u16::try_from(i).ok())
                .unwrap_or(0)
        };
        let mut nodes = Vec::with_capacity(NODES_MAX);
        for old in &order {
            let node = match self.node(*old)? {
                Node::Split {
                    layout,
                    ratio,
                    left,
                    right,
                } => Node::Split {
                    layout,
                    ratio,
                    left: new_index(effective(left)),
                    right: new_index(effective(right)),
                },
                leaf @ Node::Leaf(_) => leaf,
            };
            nodes.push(node);
        }
        self.zoomed = self
            .zoomed
            .filter(|z| *z != target && order.contains(z))
            .map(new_index);
        self.nodes = nodes;
        self.changed();
        Some(focus)
    }
    /// Ghostty's `equalize`: each split's ratio is its first child's share of
    /// the leaves along that split's orientation.
    /// # Panics
    /// If a split has an empty side, which no operation creates.
    pub fn equalize(&mut self) {
        let count = self.nodes.len();
        for index in 0..count {
            let Some(Node::Split {
                layout,
                left,
                right,
                ..
            }) = self.nodes.get(index).copied()
            else {
                continue;
            };
            let first = self.weight(left, layout);
            let second = self.weight(right, layout);
            assert!(first > 0);
            assert!(second > 0);
            #[allow(clippy::cast_precision_loss)] // At most 16 leaves.
            let share = first as f32 / (first + second) as f32;
            if let Some(Node::Split { ratio, .. }) = self.nodes.get_mut(index) {
                *ratio = share;
            }
        }
        self.changed();
    }
    fn weight(&self, from: u16, layout: Layout) -> usize {
        let mut total = 0;
        let mut stack = Vec::with_capacity(self.nodes.len());
        stack.push(from);
        while let Some(handle) = stack.pop() {
            assert!(stack.len() < self.nodes.len());
            match self.node(handle) {
                Some(Node::Split {
                    layout: inner,
                    left,
                    right,
                    ..
                }) if inner == layout => {
                    stack.push(left);
                    stack.push(right);
                }
                _ => total += 1,
            }
        }
        total
    }
}
impl SplitTree {
    /// Ghostty's normalized spatial grid: every leaf counts as 1x1, the tree
    /// spans 1x1, and each split divides its slot by its ratio.
    fn spatial(&self) -> Vec<Slot> {
        let order = self.preorder();
        let mut dimensions = alloc::vec![(1_u32, 1_u32); self.nodes.len()];
        for handle in order.iter().rev() {
            if let Some(Node::Split {
                layout,
                left,
                right,
                ..
            }) = self.node(*handle)
            {
                let a = dimensions.get(usize::from(left)).copied().unwrap_or((1, 1));
                let b = dimensions
                    .get(usize::from(right))
                    .copied()
                    .unwrap_or((1, 1));
                if let Some(d) = dimensions.get_mut(usize::from(*handle)) {
                    *d = match layout {
                        Layout::Horizontal => (a.0 + b.0, a.1.max(b.1)),
                        Layout::Vertical => (a.0.max(b.0), a.1 + b.1),
                    };
                }
            }
        }
        let (width, height) = dimensions.first().copied().unwrap_or((1, 1));
        #[allow(clippy::cast_precision_loss)] // At most 16 leaves.
        let (width, height) = (width as f32, height as f32);
        let mut slots = alloc::vec![[0.0_f32; 4]; self.nodes.len()];
        if let Some(root) = slots.first_mut() {
            *root = [0.0, 0.0, width, height];
        }
        for handle in &order {
            let Some(Node::Split {
                layout,
                ratio,
                left,
                right,
            }) = self.node(*handle)
            else {
                continue;
            };
            let [x, y, across, down] = slots.get(usize::from(*handle)).copied().unwrap_or_default();
            let (first, second) = match layout {
                Layout::Horizontal => (
                    [x, y, across * ratio, down],
                    [x + across * ratio, y, across * (1.0 - ratio), down],
                ),
                Layout::Vertical => (
                    [x, y, across, down * ratio],
                    [x, y + down * ratio, across, down * (1.0 - ratio)],
                ),
            };
            if let Some(slot) = slots.get_mut(usize::from(left)) {
                *slot = first;
            }
            if let Some(slot) = slots.get_mut(usize::from(right)) {
                *slot = second;
            }
        }
        for slot in &mut slots {
            *slot = [
                slot[0] / width,
                slot[1] / height,
                slot[2] / width,
                slot[3] / height,
            ];
        }
        slots
    }
    /// The surface to focus for `goto_split`; None when there is no other.
    #[must_use]
    pub fn goto(&self, from: u64, to: Goto) -> Option<u64> {
        let handle = self.handle(from)?;
        let target = match to {
            Goto::Previous | Goto::Next => {
                let leaves = self.leaves();
                let index = leaves.iter().position(|l| *l == from)?;
                let count = leaves.len();
                let next = if to == Goto::Next {
                    (index + 1) % count
                } else {
                    (index + count - 1) % count
                };
                *leaves.get(next)?
            }
            Goto::Direction(direction) => {
                let slots = self.spatial();
                let mut slot = *slots.get(usize::from(handle))?;
                if let Some(found) = self.nearest(&slots, handle, direction, slot) {
                    found
                } else {
                    // Wrap by shifting the target one whole grid back.
                    match direction {
                        Direction::Left => slot[0] += 1.0,
                        Direction::Right => slot[0] -= 1.0,
                        Direction::Up => slot[1] += 1.0,
                        Direction::Down => slot[1] -= 1.0,
                    }
                    self.nearest(&slots, handle, direction, slot)?
                }
            }
        };
        (target != from).then_some(target)
    }
    fn nearest(
        &self,
        slots: &[Slot],
        from: u16,
        direction: Direction,
        target: Slot,
    ) -> Option<u64> {
        let mut best: Option<(u64, f32)> = None;
        for (index, slot) in slots.iter().enumerate() {
            if index == usize::from(from) {
                continue;
            }
            let Some(Node::Leaf(id)) = self.nodes.get(index).copied() else {
                continue;
            };
            let beyond = match direction {
                Direction::Left => slot[0] + slot[2] <= target[0],
                Direction::Right => slot[0] >= target[0] + target[2],
                Direction::Up => slot[1] + slot[3] <= target[1],
                Direction::Down => slot[1] >= target[1] + target[3],
            };
            if !beyond {
                continue;
            }
            let dx = slot[0] - target[0];
            let dy = slot[1] - target[1];
            let distance = libm::sqrtf(dx * dx + dy * dy);
            if best.is_none_or(|(_, d)| distance < d) {
                best = Some((id, distance));
            }
        }
        best.map(|(id, _)| id)
    }
}
impl SplitTree {
    /// `resize_split:direction,amount` from surface `from` in a tree laid out
    /// in `area`. False when nothing moves.
    pub fn resize(
        &mut self,
        from: u64,
        direction: Direction,
        amount: u16,
        area: Rect,
        metrics: Metrics,
    ) -> bool {
        let layout = direction.layout();
        let total = match layout {
            Layout::Horizontal => area.width(),
            Layout::Vertical => area.height(),
        };
        if amount == 0 || total <= 0 {
            return false;
        }
        let Some(parent) = self.handle(from).and_then(|h| self.ancestor(h, layout)) else {
            return false;
        };
        let slots = self.spatial();
        let Some(slot) = slots.get(usize::from(parent)) else {
            return false;
        };
        let scale = match layout {
            Layout::Horizontal => slot[2],
            Layout::Vertical => slot[3],
        };
        if scale <= 0.0 {
            return false;
        }
        #[allow(clippy::cast_precision_loss)] // Pixel sizes.
        let share = (f32::from(amount) / total as f32).min(1.0);
        let delta = match direction {
            Direction::Right | Direction::Down => share,
            Direction::Left | Direction::Up => -share,
        };
        let shown = self.shown_range(parent, area, metrics);
        let Some(Node::Split { ratio, .. }) = self.nodes.get_mut(usize::from(parent)) else {
            return false;
        };
        let current = shown.map_or(*ratio, |(low, high)| ratio.clamp(low, high));
        *ratio = (current + delta / scale).clamp(0.0, 1.0);
        self.changed();
        true
    }
    /// Move a divider to the pointer at `(x, y)`.
    pub fn drag(&mut self, divider: &Divider, x: i32, y: i32, metrics: Metrics) {
        let (offset, size, min) = match divider.layout {
            Layout::Horizontal => (
                x - divider.area.left,
                divider.area.width(),
                metrics.min_width,
            ),
            Layout::Vertical => (
                y - divider.area.top,
                divider.area.height(),
                metrics.min_height,
            ),
        };
        let thickness = i32::try_from(metrics.divider).unwrap_or(1);
        let available = size - thickness;
        if available <= 0 {
            return;
        }
        let (low, high) = ratio_range(available, min);
        #[allow(clippy::cast_precision_loss)] // Pixel sizes.
        let wanted = (offset - thickness / 2) as f32 / available as f32;
        if let Some(Node::Split { layout, ratio, .. }) =
            self.nodes.get_mut(usize::from(divider.handle))
            && *layout == divider.layout
        {
            *ratio = wanted.clamp(low, high);
            self.changed();
        }
    }
    /// The nearest ancestor split of `layout` above `handle`.
    fn ancestor(&self, handle: u16, layout: Layout) -> Option<u16> {
        let mut parents = [None::<u16>; NODES_MAX];
        for (index, node) in self.nodes.iter().enumerate() {
            if let Node::Split { left, right, .. } = node {
                let index = u16::try_from(index).ok()?;
                for child in [*left, *right] {
                    if let Some(p) = parents.get_mut(usize::from(child)) {
                        *p = Some(index);
                    }
                }
            }
        }
        let mut current = handle;
        for _ in 0..NODES_MAX {
            let parent = (*parents.get(usize::from(current))?)?;
            if let Some(Node::Split { layout: found, .. }) = self.node(parent)
                && found == layout
            {
                return Some(parent);
            }
            current = parent;
        }
        None
    }
    /// The ratios a split can show in `area` (its panes at least `metrics`'
    /// minimum), or None if it is not laid out.
    fn shown_range(&self, handle: u16, area: Rect, metrics: Metrics) -> Option<(f32, f32)> {
        let rects = self.node_rects(area, metrics);
        let rect = rects.get(usize::from(handle)).copied()?;
        let Node::Split { layout, .. } = self.node(handle)? else {
            return None;
        };
        let thickness = i32::try_from(metrics.divider).ok()?;
        let (size, min) = match layout {
            Layout::Horizontal => (rect.width(), metrics.min_width),
            Layout::Vertical => (rect.height(), metrics.min_height),
        };
        (size > thickness).then(|| ratio_range(size - thickness, min))
    }
}
/// The ratios that keep both sides of `available` pixels at least `min`.
fn ratio_range(available: i32, min: u32) -> (f32, f32) {
    let min = i32::try_from(min).unwrap_or(i32::MAX);
    if available < min.saturating_mul(2) {
        return (0.5, 0.5);
    }
    #[allow(clippy::cast_precision_loss)] // Pixel sizes.
    let low = min as f32 / available as f32;
    (low, 1.0 - low)
}
/// Split `rect` at `ratio`: first pane, divider, second pane. Both panes keep
/// `min` along the split when there is room for both, else it is halved.
/// Too small for the divider (a minimized window's 0x0 area), the divider
/// and the second pane shrink to fit: no rectangle is ever inverted.
fn divide(rect: Rect, layout: Layout, ratio: f32, metrics: Metrics) -> (Rect, Rect, Rect) {
    let (start, size, min) = match layout {
        Layout::Horizontal => (rect.left, rect.width(), metrics.min_width),
        Layout::Vertical => (rect.top, rect.height(), metrics.min_height),
    };
    let size = size.max(0);
    let thickness = i32::try_from(metrics.divider).unwrap_or(1).clamp(0, size);
    let available = size - thickness;
    let min = i32::try_from(min).unwrap_or(i32::MAX);
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // Pixel sizes.
    let mut first = libm::roundf(available as f32 * ratio) as i32;
    if available < min.saturating_mul(2) {
        first = available / 2;
    } else {
        first = first.clamp(min, available - min);
    }
    let edge = start + first;
    match layout {
        Layout::Horizontal => (
            Rect {
                right: edge,
                ..rect
            },
            Rect {
                left: edge,
                right: edge + thickness,
                ..rect
            },
            Rect {
                left: edge + thickness,
                ..rect
            },
        ),
        Layout::Vertical => (
            Rect {
                bottom: edge,
                ..rect
            },
            Rect {
                top: edge,
                bottom: edge + thickness,
                ..rect
            },
            Rect {
                top: edge + thickness,
                ..rect
            },
        ),
    }
}
impl SplitTree {
    /// Each node's rectangle when the whole tree fills `area`.
    fn node_rects(&self, area: Rect, metrics: Metrics) -> Vec<Rect> {
        let mut rects = alloc::vec![Rect::default(); self.nodes.len()];
        if let Some(root) = rects.first_mut() {
            *root = area;
        }
        for handle in self.preorder() {
            let Some(Node::Split {
                layout,
                ratio,
                left,
                right,
            }) = self.node(handle)
            else {
                continue;
            };
            let rect = rects.get(usize::from(handle)).copied().unwrap_or_default();
            let (a, _, b) = divide(rect, layout, ratio, metrics);
            if let Some(slot) = rects.get_mut(usize::from(left)) {
                *slot = a;
            }
            if let Some(slot) = rects.get_mut(usize::from(right)) {
                *slot = b;
            }
        }
        rects
    }
    /// The pane a split of `at` toward `direction` would give its new
    /// surface in `area`, without splitting: its size sizes the new
    /// surface's first grid. None when `at` is missing or the tab is full.
    #[must_use]
    pub fn new_pane(
        &self,
        at: u64,
        direction: Direction,
        area: Rect,
        metrics: Metrics,
    ) -> Option<Rect> {
        let mut probe = self.clone();
        if !probe.split(at, direction, u64::MAX) {
            return None;
        }
        let mut panes = Panes::default();
        probe.layout(area, metrics, &mut panes);
        panes.rect(u64::MAX)
    }
    /// Lay the tree out in `area` into `out`, reusing its storage. A zoomed
    /// surface fills the area alone.
    pub fn layout(&self, area: Rect, metrics: Metrics, out: &mut Panes) {
        out.panes.clear();
        out.dividers.clear();
        out.margin = i32::try_from(metrics.margin).unwrap_or(0);
        if let Some(id) = self.zoomed() {
            out.panes.push(Pane { id, rect: area });
            return;
        }
        let rects = self.node_rects(area, metrics);
        for handle in self.preorder() {
            let rect = rects.get(usize::from(handle)).copied().unwrap_or_default();
            match self.node(handle) {
                Some(Node::Leaf(id)) => out.panes.push(Pane { id, rect }),
                Some(Node::Split { layout, ratio, .. }) => {
                    let (_, line, _) = divide(rect, layout, ratio, metrics);
                    out.dividers.push(Divider {
                        handle,
                        layout,
                        rect: line,
                        area: rect,
                    });
                }
                None => {}
            }
        }
    }
}

/// One node of a tree in pre-order (a split, then its first subtree, then
/// its second): what saved window state keeps of a tab's layout. Leaves
/// are numbered left to right in place of surface ids.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Leaf,
    Split { layout: Layout, ratio: f32 },
}
impl SplitTree {
    /// The tree's shape and its leaves in the same order.
    #[must_use]
    pub fn shape(&self) -> (Vec<Shape>, Vec<u64>) {
        let mut shape = Vec::with_capacity(self.nodes.len());
        let mut leaves = Vec::with_capacity(SPLITS_MAX);
        for handle in self.preorder() {
            match self.node(handle) {
                Some(Node::Leaf(id)) => {
                    shape.push(Shape::Leaf);
                    leaves.push(id);
                }
                Some(Node::Split { layout, ratio, .. }) => {
                    shape.push(Shape::Split { layout, ratio });
                }
                None => {}
            }
        }
        (shape, leaves)
    }
    /// A tree of `shape` with `ids` for its leaves, in order; None for a
    /// shape that is not one tree, holds more than `SPLITS_MAX` leaves, or
    /// does not match the ids. Ratios are kept inside 0.1..=0.9.
    #[must_use]
    pub fn from_shape(shape: &[Shape], ids: &[u64]) -> Option<Self> {
        if shape.is_empty() || shape.len() > NODES_MAX {
            return None;
        }
        // Subtree sizes, from the end: a leaf is one node, a split one more
        // than its two subtrees (which sit on top of the stack, first on top).
        let mut sizes = alloc::vec![0_usize; shape.len()];
        let mut stack: Vec<usize> = Vec::with_capacity(shape.len());
        for (index, node) in shape.iter().enumerate().rev() {
            let size = match node {
                Shape::Leaf => 1,
                Shape::Split { .. } => {
                    let first = stack.pop()?;
                    let second = stack.pop()?;
                    1 + first + second
                }
            };
            *sizes.get_mut(index)? = size;
            stack.push(size);
        }
        if stack.len() != 1 || stack.first() != Some(&shape.len()) {
            return None;
        }
        let mut nodes = Vec::with_capacity(NODES_MAX);
        let mut next = ids.iter();
        for (index, node) in shape.iter().enumerate() {
            nodes.push(match *node {
                Shape::Leaf => Node::Leaf(*next.next()?),
                Shape::Split { layout, ratio } => {
                    let first = index + 1;
                    let second = first + *sizes.get(first)?;
                    Node::Split {
                        layout,
                        ratio: if ratio.is_finite() {
                            ratio.clamp(0.1, 0.9)
                        } else {
                            0.5
                        },
                        left: u16::try_from(first).ok()?,
                        right: u16::try_from(second).ok()?,
                    }
                }
            });
        }
        if next.next().is_some() {
            return None;
        }
        let tree = Self {
            nodes,
            zoomed: None,
            generation: 0,
        };
        if tree.count() > SPLITS_MAX {
            return None;
        }
        // Distinct ids, as every leaf is one surface.
        let leaves = tree.leaves();
        for (i, id) in leaves.iter().enumerate() {
            if leaves.get(i + 1..)?.contains(id) {
                return None;
            }
        }
        Some(tree)
    }
}
