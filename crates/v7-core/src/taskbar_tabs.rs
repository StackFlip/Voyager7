//! One taskbar thumbnail per tab (`v7-taskbar-tabs`), as `ConEmu` and
//! Internet Explorer show them on Windows 7 and later.
//!
//! Each tab is stood for by a hidden proxy window that the host registers
//! with `ITaskbarList3::RegisterTab`; Windows asks that proxy for its
//! thumbnail and live-preview bitmaps. This module decides what the host has
//! to tell the taskbar: which proxies to create and destroy, their order,
//! the active one, their titles and progress, and when a bitmap Windows holds
//! has gone stale. It never touches the OS.
//!
//! A window with a single tab registers no proxy: its button shows Windows'
//! own thumbnail and peek of the whole window, as without this feature. The
//! proxies come with the second tab and all go when the window is back to
//! one, which gives the window its own button (and progress) back.
//!
//! Nothing here costs anything while nobody looks: Windows asks for a bitmap
//! only while it shows a thumbnail, so a stale bitmap is invalidated once and
//! then forgotten until Windows asks again. The answer is a bitmap of exactly
//! the box Windows asked for ([`letterbox`]): Windows 10 lays a thumbnail's
//! slot out before the bitmap arrives, at the whole box when it holds none,
//! and would stretch a smaller one into it.
extern crate alloc;
use alloc::{string::String, vec::Vec};

/// The configuration key.
pub const KEY: &str = "v7-taskbar-tabs";
/// Live thumbnails refresh at most this often while they change.
pub const REFRESH_MS: u64 = 250;

/// `v7-taskbar-tabs`: a boolean; empty resets to the default, true.
#[must_use]
pub fn parse(value: &str) -> Option<bool> {
    match value {
        "" | "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Tab thumbnails need the option and the desktop compositor: Windows 7
/// Basic and Classic keep the window's single taskbar button.
#[must_use]
pub fn enabled(option: bool, composition: bool) -> bool {
    option && composition
}

/// The fewest tabs that get their own thumbnails; fewer keep the window's
/// own button.
pub const MIN_TABS: usize = 2;

/// Whether a window with `tabs` tabs shows one thumbnail per tab, given
/// [`enabled`]. One tab keeps Windows' whole-window thumbnail and peek.
#[must_use]
pub fn grouped(on: bool, tabs: usize) -> bool {
    on && tabs >= MIN_TABS
}

/// The hollow block (`v7_vt::render::Cursor::shape` 3), an unfocused window's cursor.
pub const HOLLOW_CURSOR: u32 = 3;

/// The cursor shape (as `v7_vt::render::Cursor::shape`) a tab's thumbnail
/// and its live preview draw. The active tab's is the live window's, as
/// shown; a background tab's is hollow, as in an unfocused window, since
/// typing does not reach it.
#[must_use]
pub fn cursor(active: bool, shape: u32) -> u32 {
    if active { shape } else { HOLLOW_CURSOR }
}

/// One tab as the window shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab<'a> {
    /// Stable for the tab's lifetime.
    pub id: u64,
    pub title: &'a str,
    /// `ITaskbarList3` `TBPF_*` flags and the value out of 100.
    pub progress: (u32, u8),
}

/// One call to make on the taskbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// Create the tab's proxy and register it, last in the group.
    Create(u64),
    /// Unregister the tab's proxy and destroy it.
    Destroy(u64),
    /// Register an existing proxy again, last in the group (`replay`).
    Register(u64),
    /// Move the thumbnail in front of another (`None`: last).
    Order(u64, Option<u64>),
    /// `SetTabActive`.
    Activate(u64),
    /// The proxy's window text, which the thumbnail shows.
    Title(u64, String),
    /// The proxy's progress state and value.
    Progress(u64, u32, u8),
    /// The last proxy went: the window's own button shows again. Give it
    /// its progress again, which the taskbar may have dropped meanwhile.
    Restore,
}

#[derive(Clone, Debug)]
struct Entry {
    id: u64,
    title: String,
    progress: (u32, u8),
    /// Windows holds a bitmap from us, given at `given`.
    held: bool,
    given: u64,
    /// The tab looks different from that bitmap.
    dirty: bool,
}

/// The proxies one window has registered, in taskbar order.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    entries: Vec<Entry>,
    active: Option<u64>,
}

impl Registry {
    /// Bring the taskbar to `tabs` (in tab order) with `active` selected;
    /// `on` false, or a single tab ([`grouped`]), removes every proxy.
    /// Returns the calls to make, in order.
    pub fn sync(&mut self, on: bool, tabs: &[Tab<'_>], active: Option<u64>) -> Vec<Op> {
        let mut ops = Vec::new();
        let tabs = if grouped(on, tabs.len()) { tabs } else { &[] };
        // Closed tabs first, so a moved thumbnail never lands next to one.
        let before = self.entries.len();
        for entry in &self.entries {
            if !tabs.iter().any(|t| t.id == entry.id) {
                ops.push(Op::Destroy(entry.id));
            }
        }
        self.entries.retain(|e| tabs.iter().any(|t| t.id == e.id));
        if self.entries.len() != before && self.active.is_some_and(|id| self.index(id).is_none()) {
            self.active = None;
        }
        if before != 0 && self.entries.is_empty() {
            ops.push(Op::Restore);
        }
        for tab in tabs {
            if self.index(tab.id).is_none() {
                ops.push(Op::Create(tab.id));
                self.entries.push(Entry {
                    id: tab.id,
                    title: String::new(),
                    progress: (0, 0),
                    held: false,
                    given: 0,
                    dirty: false,
                });
            }
            if let Some(entry) = self.entries.iter_mut().find(|e| e.id == tab.id) {
                if entry.title != tab.title {
                    entry.title = tab.title.into();
                    ops.push(Op::Title(tab.id, entry.title.clone()));
                }
                if entry.progress != tab.progress {
                    entry.progress = tab.progress;
                    ops.push(Op::Progress(tab.id, tab.progress.0, tab.progress.1));
                }
            }
        }
        self.order(tabs, &mut ops);
        let active = active.filter(|id| self.index(*id).is_some());
        if active != self.active {
            // The cursor and the live preview of both tabs change.
            for id in [self.active, active].into_iter().flatten() {
                self.dirty(id);
            }
            self.active = active;
            if let Some(id) = active {
                ops.push(Op::Activate(id));
            }
        }
        ops
    }
    /// Walk the wanted order from the end, moving each thumbnail that is not
    /// already in front of its successor: no calls when nothing moved.
    fn order(&mut self, tabs: &[Tab<'_>], ops: &mut Vec<Op>) {
        let mut next: Option<u64> = None;
        for tab in tabs.iter().rev() {
            let Some(at) = self.index(tab.id) else {
                continue;
            };
            let follower = self.entries.get(at + 1).map(|e| e.id);
            if follower != next {
                let entry = self.entries.remove(at);
                let to = next
                    .and_then(|id| self.index(id))
                    .unwrap_or(self.entries.len());
                self.entries.insert(to, entry);
                ops.push(Op::Order(tab.id, next));
            }
            next = Some(tab.id);
        }
    }
    /// Every call that tells a new taskbar about the existing proxies, after
    /// `TaskbarButtonCreated`: registration in order, progress, the active
    /// tab. Titles live in the proxies' window text and survive.
    #[must_use]
    pub fn replay(&self) -> Vec<Op> {
        let mut ops: Vec<_> = self.entries.iter().map(|e| Op::Register(e.id)).collect();
        for entry in &self.entries {
            if entry.progress != (0, 0) {
                ops.push(Op::Progress(entry.id, entry.progress.0, entry.progress.1));
            }
        }
        ops.extend(self.active.map(Op::Activate));
        ops
    }
    /// The registered tabs, in taskbar order.
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.entries.iter().map(|e| e.id)
    }
    /// A tab's position in the taskbar (and so in the tab strip).
    #[must_use]
    pub fn index(&self, id: u64) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// The tab's content changed. Cheap enough for every frame.
    pub fn dirty(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.dirty = true;
        }
    }
    /// Every tab changed: a resize or a new configuration.
    pub fn all_dirty(&mut self) {
        for entry in &mut self.entries {
            entry.dirty = true;
        }
    }
    /// Windows now holds a fresh bitmap of the tab, given at `now` ms.
    pub fn provided(&mut self, id: u64, now: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.held = true;
            entry.dirty = false;
            entry.given = now;
        }
    }
    /// The tabs whose bitmaps to invalidate now (`DwmInvalidateIconicBitmaps`),
    /// and when to look again for one changed too soon after its last bitmap.
    pub fn invalidations(&mut self, now: u64) -> (Vec<u64>, Option<u64>) {
        let mut stale = Vec::new();
        let mut later: Option<u64> = None;
        for entry in &mut self.entries {
            if !(entry.held && entry.dirty) {
                continue;
            }
            let due = entry.given.saturating_add(REFRESH_MS);
            if now >= due {
                entry.held = false;
                stale.push(entry.id);
            } else {
                later = Some(later.map_or(due, |t| t.min(due)));
            }
        }
        (stale, later)
    }
}

/// The largest size within `limit` with the aspect of `source`, never
/// larger than the source and at least one pixel each way (zero when either
/// is empty).
#[must_use]
pub fn fit(source: (u32, u32), limit: (u32, u32)) -> (u32, u32) {
    if source.0 == 0 || source.1 == 0 || limit.0 == 0 || limit.1 == 0 {
        return (0, 0);
    }
    if source.0 <= limit.0 && source.1 <= limit.1 {
        return source;
    }
    let (sw, sh) = (u64::from(source.0), u64::from(source.1));
    let (lw, lh) = (u64::from(limit.0), u64::from(limit.1));
    // Width-bound when source is relatively wider than the limit.
    let (w, h) = if sw * lh >= sh * lw {
        (lw, (sh * lw + sw / 2) / sw)
    } else {
        ((sw * lh + sh / 2) / sh, lh)
    };
    (
        u32::try_from(w.clamp(1, lw)).unwrap_or(limit.0),
        u32::try_from(h.clamp(1, lh)).unwrap_or(limit.1),
    )
}

/// Where a `source`-sized image goes in a thumbnail of exactly `size`, as
/// (x, y, width, height): [`fit`] and centred, an odd leftover pixel going
/// right or below. The rest are bars ([`letterbox`]). Windows 10 sizes a
/// thumbnail's slot to the whole box it asked for when it holds no bitmap
/// yet and stretches whatever it gets into it, so a bitmap of the box itself
/// is the only one that is never distorted.
#[must_use]
pub fn placement(source: (u32, u32), size: (u32, u32)) -> (u32, u32, u32, u32) {
    let (w, h) = fit(source, size);
    if w == 0 || h == 0 {
        return (0, 0, 0, 0);
    }
    ((size.0 - w) / 2, (size.1 - h) / 2, w, h)
}

/// The live preview's `pptClient`: the client origin's offset from the frame
/// Windows draws the preview in. That is DWM's extended frame bounds when
/// known (`frame`), else the window rect; Windows 10's window rect includes
/// invisible resize borders the preview does not. Screen coordinates.
#[must_use]
pub fn preview_origin(
    client: (i32, i32),
    window: (i32, i32),
    frame: Option<(i32, i32)>,
) -> (i32, i32) {
    let (left, top) = frame.unwrap_or(window);
    (client.0 - left, client.1 - top)
}

/// Draw top-down 32-bit BGRA pixels (`from`, `stride` bytes per source row)
/// into `out`, a tightly packed thumbnail of exactly `size`: scaled into
/// [`placement`], the bars around it in the terminal's `background` (RGB),
/// everything opaque. Writes only inside `out`; allocates nothing.
pub fn letterbox(
    source: &[u8],
    from: (u32, u32),
    stride: usize,
    out: &mut [u8],
    size: (u32, u32),
    background: [u8; 3],
) {
    let [red, green, blue] = background;
    for pixel in out.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[blue, green, red, u8::MAX]);
    }
    let place = placement(from, size);
    scale_into(source, from, stride, out, size.0 as usize, place);
}

/// Downscale top-down 32-bit BGRA pixels (`stride` bytes per source row)
/// into `out` (tightly packed, `size`), averaging each output pixel's source
/// area. Alpha becomes opaque: the terminal has no transparent pixels, and
/// Windows composes thumbnail bitmaps with their alpha.
pub fn scale(source: &[u8], from: (u32, u32), stride: usize, out: &mut [u8], size: (u32, u32)) {
    scale_into(
        source,
        from,
        stride,
        out,
        size.0 as usize,
        (0, 0, size.0, size.1),
    );
}

/// [`scale`] into the rectangle (x, y, width, height) of `out`, whose rows
/// are `width` pixels.
fn scale_into(
    source: &[u8],
    from: (u32, u32),
    stride: usize,
    out: &mut [u8],
    width: usize,
    (left, top, w, h): (u32, u32, u32, u32),
) {
    let (fw, fh) = (from.0 as usize, from.1 as usize);
    let (left, top, w, h) = (left as usize, top as usize, w as usize, h as usize);
    if fw == 0 || fh == 0 || w == 0 || h == 0 {
        return;
    }
    for y in 0..h {
        let (y0, y1) = span(y, h, fh);
        for x in 0..w {
            let (x0, x1) = span(x, w, fw);
            let mut sum = [0_u64; 3];
            let mut count = 0_u64;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = sy * stride + sx * 4;
                    if let Some(pixel) = source.get(at..at + 3) {
                        for (total, value) in sum.iter_mut().zip(pixel) {
                            *total += u64::from(*value);
                        }
                        count += 1;
                    }
                }
            }
            let at = ((top + y) * width + left + x) * 4;
            if let Some(pixel) = out.get_mut(at..at + 4) {
                for (value, total) in pixel.iter_mut().zip(sum) {
                    *value = u8::try_from((total + count / 2) / count.max(1)).unwrap_or(u8::MAX);
                }
                if let Some(alpha) = pixel.get_mut(3) {
                    *alpha = u8::MAX;
                }
            }
        }
    }
}

/// The source rows or columns `[start, end)` that output `index` of `out`
/// covers, at least one.
fn span(index: usize, out: usize, source: usize) -> (usize, usize) {
    let start = index * source / out;
    let end = ((index + 1) * source / out).max(start + 1).min(source);
    (start.min(source - 1), end)
}
