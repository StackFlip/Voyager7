//! Shared tab widget. Hosts own windows, timers, menus and accessibility.
#![no_std]
#![forbid(unsafe_code)]
// UI coordinates are finite and bounded by the host and the 64-session cap.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing
)]
extern crate alloc;
use alloc::{string::String, vec, vec::Vec};
use v7_core::tab_strip::{Host, Layout, Motion, Rect, centred_title, drop_slot, pixels};
use v7_gpu_d3d11::{ATLAS_SIZE, Instance};
use v7_text::{Attrs, Bitmap, BitmapFormat, Engine, Family, GlyphRun, UnicodeSegmentation};

mod legacy;
mod profiles;
pub use legacy::{App, Chrome, Palette, Shield};
pub use profiles::{IconPixels, TabProfile};
pub type Model = (u64, String, bool);
/// Side of the Renderer's premultiplied RGBA colour atlas, in texels.
pub const COLOR_ATLAS_SIZE: u32 = 256;
/// Instance alpha that selects the colour atlas: the pixel shader returns the
/// premultiplied artwork untinted (`v7_gpu_d3d11` quad shader).
const COLOR_ARTWORK: [f32; 4] = [0.0, 0.0, 0.0, -1.0];
/// Program progress on a background tab: a colour and a percentage, or
/// `None` while the program reports progress of unknown length. The active
/// tab's progress shows along the top of the terminal instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub color: [u8; 3],
    pub value: Option<u8>,
}
/// The faint track and the filled span `(x, width)` of a mark across a tab
/// inset to `x` and `width`: the percentage from the left, or a centred third
/// for progress of unknown length (a still frame of the bouncing bar).
#[must_use]
pub fn mark_spans(x: f32, width: f32, mark: Mark) -> ((f32, f32), (f32, f32)) {
    let width = width.max(0.0);
    let fill = if let Some(value) = mark.value {
        (x, libm::roundf(width * f32::from(value.min(100)) / 100.0))
    } else {
        let third = libm::roundf(width / 3.0);
        (x + libm::roundf((width - third) / 2.0), third)
    };
    ((x, width), fill)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub background: [u8; 3],
    pub foreground: [u8; 3],
    pub active_foreground: [u8; 3],
    pub hover_foreground: [u8; 3],
    pub active: [u8; 3],
    pub hover: [u8; 3],
}
impl Theme {
    #[must_use]
    pub fn terminal(colors: &v7_core::colors::Colors) -> Self {
        let background = colors.background;
        let foreground = colors.foreground;
        let mix = |a: [u8; 3], b: [u8; 3]| {
            core::array::from_fn(|i| {
                (u16::from(*a.get(i).unwrap_or(&0)) * 7 / 8
                    + u16::from(*b.get(i).unwrap_or(&255)) / 8) as u8
            })
        };
        Self {
            background: mix(background, foreground),
            foreground,
            active_foreground: foreground,
            hover_foreground: foreground,
            active: background,
            hover: mix(background, colors.palette[4]),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    Close(usize),
    New,
    /// The ▾ profile dropdown beside "+" (ADR 0013).
    Profiles,
    Left,
    Right,
    Empty,
}
#[derive(Debug)]
struct Tab {
    id: u64,
    x: Motion,
    width: Motion,
    glyphs: Vec<Instance>,
    /// The shaped title's advance after any "…", and before: a truncated
    /// title bar title starts on the ☰ side (`title_at`).
    advance: f32,
    natural: f32,
}
#[derive(Clone, Copy, Debug)]
struct Drag {
    source: usize,
    press: (f32, f32),
    pointer: (f32, f32),
    offset: f32,
    started: bool,
    slot: usize,
    /// Ctrl: the drop copies the tab, so the original stays in its slot.
    copy: bool,
}
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // Independent host and widget states.
pub struct Widget {
    pub layout: Layout,
    pub host: Host,
    /// Flat is the Windows 8/10/11 strip; the others are Windows 7 frames.
    pub chrome: Chrome,
    /// System colours for the Basic and Classic chromes.
    pub palette: Palette,
    /// Window activation; the Windows 7 chromes dim when inactive.
    pub focused: bool,
    /// Left button held over a control, for pressed states.
    pub down: bool,
    /// Host-owned application button drawn in the Windows 7 chromes.
    pub app: Option<App>,
    /// The administrator shield beside it (Windows 7 chromes, elevated).
    pub shield: Option<Shield>,
    pub theme: Theme,
    pub model: Vec<Model>,
    /// Progress marks by tab index, as in `model`.
    pub marks: Vec<Option<Mark>>,
    pub atlas: Vec<u8>,
    /// Premultiplied RGBA colour glyphs (emoji), `COLOR_ATLAS_SIZE` square,
    /// uploaded beside `atlas`. Texel (0,0) stays clear.
    pub colors: Vec<u8>,
    pub instances: Vec<Instance>,
    pub hover: Hit,
    pub dirty: bool,
    tabs: Vec<Tab>,
    pointer: (f32, f32),
    scroll: Motion,
    scroll_target: f32,
    drag: Option<Drag>,
    /// The pointer x of a tab dragged in from another window.
    incoming: Option<f32>,
    /// The new-tab button's x: after the resting slots, sliding when their
    /// count changes, never chasing a dragged tab.
    plus: Motion,
    /// The ▾ profile dropdown beside "+" and each tab's profile
    /// (`profiles.rs`); `retext` lays the titles out again for new icons.
    dropdown: bool,
    profiles: Vec<TabProfile>,
    retext: bool,
    /// The title bar (`set_title_bar`): the window width the active tab's
    /// title centres on, instead of showing the tabs.
    title_bar: Option<f32>,
    /// Put the "+" where the new mode has it at the next `update`, without
    /// sliding across the row.
    replace_plus: bool,
}
impl Widget {
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        let mut atlas = vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        if let Some(pixel) = atlas.first_mut() {
            *pixel = 255;
        }
        Self {
            layout: Layout::new(Rect::default(), 12.0, 0),
            host: Host::Client,
            chrome: Chrome::Flat,
            palette: Palette::default(),
            focused: true,
            down: false,
            app: None,
            shield: None,
            theme,
            model: Vec::new(),
            marks: Vec::new(),
            atlas,
            colors: vec![0; (COLOR_ATLAS_SIZE * COLOR_ATLAS_SIZE * 4) as usize],
            instances: Vec::with_capacity(v7_gpu_d3d11::INSTANCE_CAP),
            hover: Hit::Empty,
            dirty: true,
            tabs: Vec::new(),
            pointer: (-1.0, -1.0),
            scroll: Motion::new(0.0),
            scroll_target: 0.0,
            drag: None,
            incoming: None,
            plus: Motion::new(0.0),
            dropdown: false,
            profiles: Vec::new(),
            retext: false,
            title_bar: None,
            replace_plus: false,
        }
    }
    /// Windows 10+ caption with one tab (`v7_core::caption::title_bar`):
    /// `Some(window width)` shows no tab, only the active tab's title centred
    /// on the window (`centred_title`) and "+" ▾ at the row's right end, as
    /// Ghostty's GTK header bar does; None shows the tabs. The row keeps its
    /// height in both, so the terminal below never moves.
    pub fn set_title_bar(&mut self, window: Option<f32>) {
        #[allow(clippy::float_cmp)] // Client widths are exact cache keys.
        if self.title_bar == window {
            return;
        }
        if self.title_bar.is_some() != window.is_some() {
            // Titles are shaped to the room the mode gives them.
            self.retext = true;
            self.replace_plus = true;
            self.cancel();
        }
        self.title_bar = window;
        self.dirty = true;
    }
    /// Whether the row shows the active tab's title instead of the tabs.
    #[must_use]
    pub fn titled(&self) -> bool {
        self.title_bar.is_some()
    }
    /// The title bar's "+": at the row's right end, the ▾ after it.
    fn title_plus(&self) -> f32 {
        self.layout.row.right() - self.dropdown_width() - self.layout.button
    }
    /// The span the title bar's title stays in: half a unit clear of the ☰
    /// cell on the left (the row starts after it) and of the "+" on the right.
    #[must_use]
    pub fn title_span(&self) -> (f32, f32) {
        let pad = pixels(self.layout.unit * 0.5);
        let left = self.layout.row.x + pad;
        (left, (self.title_plus() - pad).max(left))
    }
    /// The title bar's title: its tab and where it starts. None when the row
    /// shows the tabs.
    #[must_use]
    pub fn title_at(&self) -> Option<(usize, f32)> {
        let window = self.title_bar?;
        let i = self.model.iter().position(|t| t.2).unwrap_or(0);
        let tab = self.tabs.get(i)?;
        let (left, right) = self.title_span();
        Some((
            i,
            centred_title(window, left, right, self.icon_space(i) + tab.natural),
        ))
    }
    /// Returns whether text atlas contents changed. Stable IDs retain motion.
    #[allow(clippy::float_cmp)] // Layout inputs are pixel-snapped cache keys.
    pub fn update(&mut self, model: &[Model], row: Rect, unit: f32, engine: &mut Engine) -> bool {
        if let Some(drag) = self.drag {
            let source = self.model.get(drag.source).map(|tab| tab.0);
            if source.is_none()
                || self
                    .model
                    .iter()
                    .map(|tab| tab.0)
                    .ne(model.iter().map(|tab| tab.0))
                || model.iter().find(|tab| tab.2).map(|tab| tab.0) != source
            {
                self.cancel();
            }
        }
        let changed = self.model != model
            || self.layout.unit != unit
            || self.layout.row.width != row.width
            || core::mem::take(&mut self.retext);
        self.dirty |= changed || self.layout.row != row;
        // An incoming tab lays out one more slot, so the gap fits.
        let count = model.len()
            + usize::from(self.incoming.is_some())
            + usize::from(self.copy_slot().is_some());
        // The tabs and "+" leave room for the ▾ beside "+".
        let reserve = profiles::dropdown_width(self.dropdown, unit);
        let narrow = Rect::new(row.x, row.y, (row.width - reserve).max(0.0), row.height);
        self.layout = Layout::new(narrow, unit, count.min(64) as u16);
        self.layout.row = row;
        let first = self.tabs.is_empty();
        if changed {
            let mut previous = core::mem::take(&mut self.tabs);
            let initial = previous.is_empty();
            self.tabs = model
                .iter()
                .enumerate()
                .map(|(i, (id, _, _))| {
                    previous.iter().position(|t| t.id == *id).map_or_else(
                        || Tab {
                            id: *id,
                            x: Motion::new(self.layout.tab(i as u16, 0.0).x),
                            width: Motion::new(
                                if initial
                                    && (model.len() == 1 || !model.get(i).is_some_and(|t| t.2))
                                {
                                    self.layout.width
                                } else {
                                    0.0
                                },
                            ),
                            glyphs: Vec::new(),
                            advance: 0.0,
                            natural: 0.0,
                        },
                        |n| previous.remove(n),
                    )
                })
                .collect();
            let selected = model.iter().position(|t| t.2);
            if (selected != self.model.iter().position(|t| t.2) || model.len() != self.model.len())
                && let Some(i) = selected
            {
                self.scroll_target = self.layout.reveal(i as u16, self.scroll_target);
            }
            self.model = model.to_vec();
            self.text(engine);
        }
        self.scroll_target = self.layout.scroll(self.scroll_target);
        self.place_plus(first);
        changed
    }
    /// Put the "+" in place at once: on the first layout, in the title bar
    /// (it follows the row's end), and out of it after the tabs already
    /// shown, so a tab being added (or carried in) pushes it as usual.
    fn place_plus(&mut self, first: bool) {
        if first || self.title_bar.is_some() {
            self.plus = Motion::new(self.plus_target());
        } else if core::mem::take(&mut self.replace_plus) {
            let shown = self.tabs.iter().filter(|t| t.width.value > 0.0).count();
            self.plus = Motion::new(self.layout.viewport.x + shown as f32 * self.layout.pitch());
        }
    }
    /// Replace the progress marks; returns whether they changed.
    /// A tab dragged from another window hovers at `x` (None: it left):
    /// the slot under it opens as an own drag's does.
    #[allow(clippy::float_cmp)] // Pointer positions are exact message coordinates.
    pub fn set_incoming(&mut self, x: Option<f32>) {
        if self.incoming != x {
            self.incoming = x;
            self.dirty = true;
        }
    }
    /// The slot that stands open: an own drag's, else an incoming tab's.
    #[must_use]
    pub fn gap(&self) -> Option<usize> {
        self.moving()
            .map(|d| d.slot)
            .or_else(|| self.copy_slot())
            .or_else(|| self.incoming.map(|x| self.slot_at(x)))
    }
    pub fn set_marks(&mut self, marks: &[Option<Mark>]) -> bool {
        if self.marks.as_slice() == marks {
            return false;
        }
        self.marks.clear();
        self.marks.extend_from_slice(marks);
        self.dirty = true;
        true
    }
    /// The background tab `i`'s mark and the rectangle its line spans.
    fn mark(&self, i: usize, rect: Rect, bottom: f32) -> Option<(Mark, Rect)> {
        if self.model.get(i).is_none_or(|t| t.2) {
            return None;
        }
        let mark = self.marks.get(i).copied().flatten()?;
        let unit = self.layout.unit;
        let thickness = v7_core::tab_strip::pixels(unit / 6.0).max(2.0);
        let inset = v7_core::tab_strip::pixels(unit * 0.75);
        // Along the tab's bottom edge, clear of the title's descenders.
        let y = bottom - thickness - v7_core::tab_strip::pixels(unit / 12.0).max(1.0);
        Some((
            mark,
            Rect::new(
                rect.x + inset,
                y,
                (rect.width - 2.0 * inset).max(0.0),
                thickness,
            ),
        ))
    }
    pub fn wheel(&mut self, notches: f32) {
        self.scroll_target = self
            .layout
            .scroll(self.scroll_target - notches * self.layout.pitch());
        self.dirty = true;
    }
    #[must_use]
    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if !self.layout.row.contains(x, y) {
            return Hit::Empty;
        }
        if self.title_bar.is_some() {
            return if self.new_tab_bounds().contains(x, y) {
                Hit::New
            } else if self.dropdown_bounds().contains(x, y) {
                Hit::Profiles
            } else {
                Hit::Empty
            };
        }
        if x < self.layout.viewport.x {
            return if x < self.layout.row.x + self.layout.unit * 1.8 {
                Hit::Left
            } else {
                Hit::Right
            };
        }
        for (i, t) in self.tabs.iter().enumerate() {
            let rect = self.tab_rect(t);
            if rect.contains(x, y) {
                return if x >= rect.right() - self.layout.button
                    && y >= rect.y + rect.height * 0.05
                    && y < rect.y + rect.height * 0.95
                    && (self.model.get(i).is_some_and(|t| t.2)
                        || self.hover == Hit::Tab(i)
                        || self.hover == Hit::Close(i))
                {
                    Hit::Close(i)
                } else {
                    Hit::Tab(i)
                };
            }
        }
        if self.new_tab_bounds().contains(x, y) {
            Hit::New
        } else if self.dropdown_bounds().contains(x, y) {
            Hit::Profiles
        } else {
            Hit::Empty
        }
    }
    /// The new-tab slot right after the last tab. Hit-testing and the Windows 7
    /// button share it; a later profile dropdown (the "▾" half of a split
    /// "+ ▾" control) extends this slot to the right.
    #[must_use]
    pub fn new_tab_bounds(&self) -> Rect {
        let scroll = if self.title_bar.is_some() {
            0.0
        } else {
            self.scroll.value
        };
        Rect::new(
            self.plus.value - scroll,
            self.layout.row.y,
            self.layout.button,
            self.layout.row.height,
        )
    }
    pub fn pointer(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        let hit = self.hit(x, y);
        self.dirty |= self.hover != hit;
        self.hover = hit;
        if let Some(drag) = &mut self.drag {
            drag.pointer = (x, y);
            drag.started |= (x - drag.press.0).abs() > self.layout.unit
                || (y - drag.press.1).abs() > self.layout.unit;
            let started = drag.started;
            let source = drag.source;
            self.dirty = true;
            if started && self.layout.row.contains(x, y) {
                let slot = self.slot(x, source);
                if let Some(drag) = &mut self.drag {
                    drag.slot = slot;
                }
            }
        }
    }
    #[must_use]
    /// Tab `index`'s rectangle; None in the title bar, which shows no tab.
    pub fn tab_bounds(&self, index: usize) -> Option<Rect> {
        if self.title_bar.is_some() {
            return None;
        }
        self.tabs.get(index).map(|tab| self.tab_rect(tab))
    }
    #[must_use]
    pub fn pressed(&self) -> bool {
        self.drag.is_some()
    }
    pub fn press(&mut self, index: usize, x: f32, y: f32) {
        if let Some(tab) = self.tabs.get(index) {
            self.drag = Some(Drag {
                source: index,
                press: (x, y),
                pointer: (x, y),
                offset: x - tab.x.value + self.scroll.value,
                started: false,
                slot: index,
                copy: false,
            });
        }
    }
    /// A copy drag of tab `index` picked up again with the pointer at `x`,
    /// `y` (from a torn-off window put back): grabbed by the tab's middle.
    pub fn resume(&mut self, index: usize, x: f32, y: f32) {
        let Some(rect) = self.tab_bounds(index) else {
            return;
        };
        let row = self.layout.row;
        self.press(index, rect.x + rect.width * 0.5, row.y + row.height * 0.5);
        if let Some(drag) = &mut self.drag {
            drag.started = true;
            drag.copy = true;
        }
        self.pointer(x, y);
    }
    /// Ctrl went down or up during a drag: copy or move, live.
    pub fn set_copy(&mut self, copy: bool) {
        if let Some(drag) = self.drag.as_mut().filter(|d| d.copy != copy) {
            drag.copy = copy;
            self.dirty = true;
        }
    }
    /// A started drag that moves its tab.
    fn moving(&self) -> Option<Drag> {
        self.drag.filter(|d| d.started && !d.copy)
    }
    /// The tab a started move drag carries along.
    pub(crate) fn moving_source(&self) -> Option<usize> {
        self.moving().map(|d| d.source)
    }
    /// A started copy drag with the pointer in the row: the slot its copy takes
    /// among all the tabs.
    fn copy_slot(&self) -> Option<usize> {
        let d = self.drag.filter(|d| d.started && d.copy)?;
        self.layout
            .row
            .contains(d.pointer.0, d.pointer.1)
            .then(|| self.slot_at(d.pointer.0))
    }
    /// Reordering only commits inside this host. Esc/capture loss cancels it.
    /// The dragged tab, its slot (among the others for a move, among all the
    /// tabs for a copy) and whether it is a copy, for a drop inside the row.
    pub fn release(&mut self) -> Option<(usize, usize, bool)> {
        let copy = self.copy_slot();
        let drag = self.drag.take()?;
        self.dirty = true;
        if drag.copy {
            return copy.map(|slot| (drag.source, slot, true));
        }
        (drag.started && self.layout.row.contains(drag.pointer.0, drag.pointer.1)).then_some((
            drag.source,
            drag.slot,
            false,
        ))
    }
    /// The tab a copy drag shows under the pointer, inside the row.
    pub(crate) fn ghost(&self) -> Option<usize> {
        self.copy_slot()?;
        self.drag.map(|d| d.source)
    }
    /// Draw with the copy drag's tab moved under the pointer, then its badge:
    /// a "+" plate like the one on Windows' drag-copy cursor.
    pub(crate) fn with_ghost(&mut self, draw: impl FnOnce(&mut Self)) {
        let Some(d) = self.drag else {
            return;
        };
        let x = d.pointer.0 + self.scroll.value - d.offset;
        let Some(saved) = self
            .tabs
            .get_mut(d.source)
            .map(|t| core::mem::replace(&mut t.x.value, x))
        else {
            return;
        };
        draw(self);
        let rect = self.tab_bounds(d.source);
        if let Some(tab) = self.tabs.get_mut(d.source) {
            tab.x.value = saved;
        }
        if let Some(rect) = rect {
            let side = v7_core::tab_strip::pixels(self.layout.unit * 1.4);
            let badge = Rect::new(
                rect.right() - side - v7_core::tab_strip::pixels(self.layout.unit * 0.25),
                rect.y + libm::roundf((rect.height - side) * 0.5),
                side,
                side,
            );
            let clip = self.layout.row;
            quad(&mut self.instances, clip, badge, [0, 0, 0], None);
            let inner = Rect::new(badge.x + 1.0, badge.y + 1.0, side - 2.0, side - 2.0);
            quad(&mut self.instances, clip, inner, [255, 255, 255], None);
            icon(
                &mut self.instances,
                clip,
                inner,
                '+',
                [0, 0, 0],
                self.layout.unit,
            );
        }
    }
    pub fn cancel(&mut self) {
        self.drag = None;
        self.dirty = true;
    }
    /// A started drag that leaves the strip: the dragged tab and the grab
    /// point that puts the pointer on the first slot of a new strip. A lone
    /// tab leaves as soon as it moves (its window follows); others once the
    /// pointer is a unit beyond the row or outside `width`.
    #[must_use]
    pub fn leaving(&self, width: f32) -> Option<(usize, (f32, f32))> {
        let d = self.drag.filter(|d| d.started)?;
        let (row, unit, (x, y)) = (self.layout.row, self.layout.unit, d.pointer);
        (self.tabs.len() == 1
            || y < row.y - unit
            || y > row.y + row.height + unit
            || x < 0.0
            || x > width)
            .then_some((d.source, (self.layout.viewport.x + d.offset, d.press.1)))
    }
    /// Where the new-tab button rests: after every laid-out slot (Windows
    /// Terminal and Chrome keep it there while a tab is dragged).
    fn plus_target(&self) -> f32 {
        if self.title_bar.is_some() {
            return self.title_plus();
        }
        let slots = self.tabs.len()
            + usize::from(self.incoming.is_some())
            + usize::from(self.copy_slot().is_some());
        self.layout.viewport.x + slots as f32 * self.layout.pitch()
    }
    /// The insertion index for a tab dropped at `x` from elsewhere.
    #[must_use]
    /// Read from the resting layout, so an open gap does not move it.
    pub fn slot_at(&self, x: f32) -> usize {
        let mut spans = [(0.0, 0.0); 64];
        let count = self.tabs.len().min(64);
        for (i, span) in spans.iter_mut().enumerate().take(count) {
            let rect = self.layout.tab(i as u16, self.scroll.value);
            *span = (rect.x, rect.width);
        }
        drop_slot(spans.get(..count).unwrap_or(&[]), x)
    }
    /// The drop slot at `x` among the tabs other than `skip`.
    fn slot(&self, x: f32, skip: usize) -> usize {
        let mut spans = [(0.0, 0.0); 64];
        let mut length = 0;
        for (index, tab) in self.tabs.iter().enumerate() {
            if index != skip
                && let Some(span) = spans.get_mut(length)
            {
                *span = (tab.x.value - self.scroll.value, self.layout.width);
                length += 1;
            }
        }
        drop_slot(spans.get(..length).unwrap_or(&[]), x)
    }
    fn tab_rect(&self, tab: &Tab) -> Rect {
        let row = self.layout.tab(0, 0.0);
        Rect::new(
            tab.x.value - self.scroll.value,
            row.y,
            tab.width.value,
            row.height,
        )
    }
    /// Builds only widget instances. Terminal capture is never part of this path.
    pub fn frame(&mut self, dt: f32, animations: bool) -> bool {
        self.instances.clear();
        let mut moving = self.scroll.step(self.scroll_target, dt, animations);
        // The title bar's "+" follows the row's end at once, as on a resize.
        moving |= self.plus.step(
            self.plus_target(),
            dt,
            animations && self.title_bar.is_none(),
        );
        let mut position = self.layout.viewport.x;
        let drag = self.moving();
        let incoming = self
            .incoming
            .map(|x| self.slot_at(x))
            .or_else(|| self.copy_slot())
            .filter(|_| drag.is_none());
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let slot = incoming.map_or(i, |gap| i + usize::from(i >= gap));
            let slot = drag.map_or(slot, |d| {
                if i == d.source {
                    d.slot
                } else {
                    let reduced = if i > d.source { i - 1 } else { i };
                    reduced + usize::from(reduced >= d.slot)
                }
            });
            let target = if let Some(d) = drag.filter(|d| d.source == i) {
                d.pointer.0 + self.scroll.value - d.offset
            } else if drag.is_some() || incoming.is_some() {
                self.layout.viewport.x + slot as f32 * self.layout.pitch()
            } else {
                position
            };
            moving |= tab
                .x
                .step(target, dt, animations && drag.is_none_or(|d| d.source != i));
            moving |= tab.width.step(self.layout.width, dt, animations);
            position += tab.width.value + self.layout.gap;
        }
        self.hover = self.hit(self.pointer.0, self.pointer.1);
        if self.chrome == Chrome::Flat {
            self.draw();
        } else {
            legacy::draw(self);
        }
        self.dirty = moving;
        moving
    }
}

/// Whether a title has a character that no face in `engine` draws, shaped as
/// `Widget` shapes titles. The Windows hosts load only Segoe UI, which lacks
/// symbols such as Claude Code's ✳; they add a symbol face once when this is true.
#[must_use]
pub fn needs_symbols(engine: &mut Engine, model: &[Model]) -> bool {
    let mut any = false;
    missing_clusters(engine, model, |_| any = true);
    any
}

/// Each cluster of the titles that no face in `engine` draws, shaped as
/// `Widget` shapes titles (repeats included).
pub fn missing_clusters(engine: &mut Engine, model: &[Model], mut visit: impl FnMut(&str)) {
    let mut run = GlyphRun::new(512);
    let attrs = Attrs::new().family(Family::SansSerif);
    for (_, title, _) in model.iter().filter(|(_, title, _)| !title.is_ascii()) {
        let text: String = title.chars().take(256).collect();
        engine.shape(&text, &attrs, 12.0, &mut run);
        for range in run.missing_clusters() {
            if let Some(cluster) = text.get(range.start as usize..range.end as usize) {
                visit(cluster);
            }
        }
    }
}

/// Each distinct emoji cluster in the titles, as `Widget` reads them, with
/// whether it asks for emoji presentation (🚀, ✅, 🔔, ✳️) or keeps text
/// presentation by default (✳, ©). Hosts bind the first kind to a colour face.
pub fn emoji_clusters(model: &[Model], mut visit: impl FnMut(&str, bool)) {
    let mut seen: Vec<&str> = Vec::new();
    for (_, title, _) in model.iter().filter(|(_, title, _)| !title.is_ascii()) {
        let end = title
            .char_indices()
            .nth(256)
            .map_or(title.len(), |(i, _)| i);
        for cluster in title.get(..end).unwrap_or(title).graphemes(true) {
            if seen.len() < 512
                && !seen.contains(&cluster)
                && v7_text::discovery::emoji_symbol(cluster)
            {
                seen.push(cluster);
                visit(cluster, v7_text::discovery::emoji_presentation(cluster));
            }
        }
    }
}

/// Place an RGBA bitmap in the colour atlas row by row; its normalized edges,
/// or `None` when the atlas is full.
fn pack_color(
    colors: &mut [u8],
    cursor: &mut (u32, u32, u32),
    bitmap: &Bitmap,
) -> Option<[f32; 4]> {
    let (w, h) = (bitmap.width(), bitmap.height());
    let edge = COLOR_ATLAS_SIZE;
    if w == 0 || h == 0 || w + 2 >= edge {
        return None;
    }
    if cursor.0 + w + 1 >= edge {
        *cursor = (1, cursor.1 + cursor.2 + 1, 0);
    }
    if cursor.1 + h + 1 >= edge {
        return None;
    }
    copy_color(colors, (cursor.0, cursor.1), bitmap);
    let at = (cursor.0, cursor.1);
    cursor.0 += w + 1;
    cursor.2 = cursor.2.max(h);
    let n = |v: u32| v as f32 / edge as f32;
    Some([n(at.0), n(at.1), n(at.0 + w), n(at.1 + h)])
}
/// Copy one straight-alpha RGBA bitmap into the colour atlas at `at`,
/// premultiplied, as the Surface stores colour glyphs.
fn copy_color(colors: &mut [u8], at: (u32, u32), bitmap: &Bitmap) {
    let (w, h) = (bitmap.width(), bitmap.height());
    for y in 0..h {
        for x in 0..w {
            let source = ((y * w + x) * 4) as usize;
            let target = (((at.1 + y) * COLOR_ATLAS_SIZE + at.0 + x) * 4) as usize;
            if let (Some(&[r, g, b, a]), Some(pixel)) = (
                bitmap.data().get(source..source + 4),
                colors.get_mut(target..target + 4),
            ) {
                let pm = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
                pixel.copy_from_slice(&[pm(r), pm(g), pm(b), a]);
            }
        }
    }
}

impl Widget {
    #[allow(clippy::too_many_lines)] // Bounded atlas packing transaction.
    fn text(&mut self, engine: &mut Engine) {
        self.atlas.fill(0);
        if let Some(pixel) = self.atlas.first_mut() {
            *pixel = 255;
        }
        self.colors.fill(0);
        let mut color_cursor = (1_u32, 1_u32, 0_u32);
        let mut run = GlyphRun::new(512);
        let mut bitmap = Bitmap::new(256 * 256 * 4);
        let attrs = Attrs::new().family(Family::SansSerif);
        let size = self.layout.unit;
        let mut cursor = (1_u32, 1_u32, 0_u32);
        let spaces: Vec<f32> = (0..self.tabs.len()).map(|i| self.icon_space(i)).collect();
        // The title bar's title may take the whole span between its buttons.
        let room = self.title_bar.map(|_| {
            let (left, right) = self.title_span();
            right - left
        });
        for ((tab, (_, title, _)), space) in self.tabs.iter_mut().zip(&self.model).zip(spaces) {
            tab.glyphs.clear();
            let width =
                room.map_or(self.layout.width - self.layout.button - size, |room| room) - space;
            let width = width.max(0.0);
            let mut text: String = title.chars().take(256).collect();
            engine.shape(&text, &attrs, size, &mut run);
            tab.natural = run.glyphs().last().map_or(0.0, |g| g.x() + g.advance());
            if run
                .glyphs()
                .last()
                .is_some_and(|g| g.x() + g.advance() > width)
            {
                let end = run
                    .glyphs()
                    .iter()
                    .find(|g| g.x() + g.advance() > width - size)
                    .map_or(0, |g| g.cluster().start as usize);
                text.truncate(end.min(text.len()));
                text.push('…');
                engine.shape(&text, &attrs, size, &mut run);
            }
            tab.advance = run.glyphs().last().map_or(0.0, |g| g.x() + g.advance());
            for glyph in run.glyphs() {
                engine.rasterize(glyph, size, &mut bitmap);
                let (w, h) = (bitmap.width(), bitmap.height());
                let (ox, oy) = glyph.offset();
                let rect = [
                    glyph.x() + ox + bitmap.left() as f32,
                    size * 1.6 - oy - bitmap.top() as f32,
                    w as f32,
                    h as f32,
                ];
                // Colour artwork keeps its own pixels; once the colour atlas
                // is full, later colour glyphs fall back to tinted coverage.
                if bitmap.format() == BitmapFormat::Rgba
                    && let Some(uv) = pack_color(&mut self.colors, &mut color_cursor, &bitmap)
                {
                    tab.glyphs.push(Instance {
                        rect,
                        uv,
                        color: COLOR_ARTWORK,
                    });
                    continue;
                }
                if cursor.0 + w + 1 >= ATLAS_SIZE {
                    cursor.0 = 1;
                    cursor.1 += cursor.2 + 1;
                    cursor.2 = 0;
                }
                if cursor.1 + h >= ATLAS_SIZE - if self.host == Host::Caption { 64 } else { 0 } {
                    break;
                }
                for y in 0..h {
                    for x in 0..w {
                        let stride = if bitmap.format() == BitmapFormat::Alpha {
                            1
                        } else {
                            4
                        };
                        let offset = if stride == 1 { 0 } else { 3 };
                        let alpha = bitmap
                            .data()
                            .get(((y * w + x) * stride + offset) as usize)
                            .copied()
                            .unwrap_or(0);
                        if let Some(pixel) = self
                            .atlas
                            .get_mut(((cursor.1 + y) * ATLAS_SIZE + cursor.0 + x) as usize)
                        {
                            *pixel = alpha;
                        }
                    }
                }
                tab.glyphs.push(Instance {
                    rect,
                    uv: [
                        cursor.0 as f32 / 2048.0,
                        cursor.1 as f32 / 2048.0,
                        (cursor.0 + w) as f32 / 2048.0,
                        (cursor.1 + h) as f32 / 2048.0,
                    ],
                    color: [1.0; 4],
                });
                cursor.0 += w + 1;
                cursor.2 = cursor.2.max(h);
            }
        }
    }
    fn draw(&mut self) {
        let row = self.layout.row;
        quad(&mut self.instances, row, row, self.theme.background, None);
        if self.title_bar.is_some() {
            self.draw_title();
            let right = self.new_tab_bounds().x;
            self.new_tab(right);
            self.draw_dropdown(self.theme.foreground, self.theme.hover, self.theme.active);
            return;
        }
        let clip = self.layout.viewport;
        if let Some(gap) = self.gap() {
            let mut slot = self.layout.tab(gap as u16, self.scroll.value);
            slot.x += self.layout.gap * 0.5;
            rounded_top(
                &mut self.instances,
                clip,
                slot,
                self.layout.unit * 0.75,
                self.theme.hover,
            );
        }
        let active = self.model.iter().position(|t| t.2);
        for i in 0..self.tabs.len() {
            if Some(i) != active && self.moving().is_none_or(|d| d.source != i) {
                self.draw_tab(i);
            }
        }
        if let Some(i) = active {
            self.draw_tab(i);
        }
        if let Some(d) = self.moving()
            && Some(d.source) != active
        {
            self.draw_tab(d.source);
        }
        if let Some(ghost) = self.ghost() {
            self.with_ghost(|w| w.draw_tab(ghost));
        }
        let right = self.new_tab_bounds().x;
        self.new_tab(right);
        self.draw_dropdown(self.theme.foreground, self.theme.hover, self.theme.active);
        if self.layout.maximum_scroll > 0.0 {
            for (n, enabled) in [
                (0, self.scroll_target > 0.0),
                (1, self.scroll_target < self.layout.maximum_scroll),
            ] {
                let rect = Rect::new(
                    row.x + n as f32 * self.layout.unit * 1.8,
                    row.y,
                    self.layout.unit * 1.8,
                    row.height,
                );
                let color = if enabled {
                    self.theme.foreground
                } else {
                    self.theme.hover
                };
                icon(
                    &mut self.instances,
                    row,
                    rect,
                    if n == 0 { '‹' } else { '›' },
                    color,
                    self.layout.unit,
                );
            }
        }
    }
    /// The title bar's title (`title_at`), in the active tab's text colour,
    /// which dims with the window. It sits on the caption buttons' centre
    /// line, as the elevated status label does (`caption::status_rows`): the
    /// middle of Segoe UI's cap height and x-height on the row's middle.
    /// A coloured tab (`v7-profile-tab-color`) keeps its colour as a short
    /// accent line under the title, where a background tab's progress mark
    /// runs; the bar itself stays neutral, so the title keeps its contrast.
    fn draw_title(&mut self) {
        let Some((i, x)) = self.title_at() else {
            return;
        };
        let unit = self.layout.unit;
        let row = self.layout.row;
        let bottom = row.y + row.height;
        let baseline = libm::roundf(bottom * 0.5 + unit * 0.3);
        let (left, right) = self.title_span();
        let clip = Rect::new(left, row.y, right - left, row.height);
        let space = self.icon_space(i);
        // `draw_profile` sets the icon half a unit into the rect it is given.
        let icon = Rect::new(x - pixels(unit * 0.5), row.y, space, row.height);
        self.draw_profile(i, icon, baseline - unit * 0.3, clip);
        let foreground = rgba(self.theme.active_foreground);
        let accent = self.tab_color(i);
        let Some(tab) = self.tabs.get(i) else {
            return;
        };
        let text = x + space;
        let advance = tab.advance;
        for glyph in &tab.glyphs {
            let r = glyph.rect;
            let color = if glyph.color[3] < 0.0 {
                COLOR_ARTWORK
            } else {
                foreground
            };
            quad_rgba(
                &mut self.instances,
                clip,
                Rect::new(text + r[0], baseline - unit * 1.6 + r[1], r[2], r[3]),
                color,
                Some(glyph.uv),
            );
        }
        if let Some(color) = accent {
            let thickness = pixels(unit / 6.0).max(2.0);
            let y = bottom - thickness - pixels(unit / 12.0).max(1.0);
            let width = libm::ceilf(advance).min(right - text);
            quad(
                &mut self.instances,
                clip,
                Rect::new(text, y, width, thickness),
                color,
                None,
            );
        }
    }
    /// The new-tab "+" right of the last tab.
    fn new_tab(&mut self, right: f32) {
        let clip = self.layout.viewport;
        // "+" sits on the tabs' vertical centre, as the caption ☰ does, with
        // the ☰'s rounded plate on hover (tab hover colour) and while pressed
        // (the active tab's colour), narrowed to the "+" slot.
        let tab = self.layout.tab(0, 0.0);
        let slot = Rect::new(right, tab.y, self.layout.button, tab.height);
        let plate = self.control_plate(slot);
        if self.hover == Hit::New {
            let color = if self.down {
                self.theme.active
            } else {
                self.theme.hover
            };
            let radius = self.layout.unit * 7.0 / 12.0;
            rounded_close(&mut self.instances, clip, plate, radius, color);
        }
        // Centred on the plate, so the "+" sits in it whether it shows or not.
        icon(
            &mut self.instances,
            clip,
            plate,
            '+',
            self.theme.foreground,
            self.layout.unit,
        );
    }
    /// The hover plate of the "+" or ▾ in `slot`: two units tall on the
    /// tabs' centre, a third of a unit narrower than the slot, on whole
    /// pixels so the glyph centred on it is centred on what shows.
    pub(crate) fn control_plate(&self, slot: Rect) -> Rect {
        let unit = self.layout.unit;
        let height = pixels(unit * 2.0);
        let width = slot.width - pixels(unit / 3.0);
        Rect::new(
            slot.x + libm::floorf((slot.width - width) * 0.5),
            libm::floorf(slot.y + slot.height * 0.5) - libm::floorf(height * 0.5),
            width,
            height,
        )
    }
    #[allow(clippy::too_many_lines)] // Ordered background, title and close overlays.
    fn draw_tab(&mut self, i: usize) {
        let Some(tab) = self.tabs.get(i) else {
            return;
        };
        let rect = self.tab_rect(tab);
        let clip = self.layout.viewport;
        let active = self.model.get(i).is_some_and(|t| t.2);
        let hot = self.hover == Hit::Tab(i) || self.hover == Hit::Close(i);
        // A coloured tab is filled in every state (ADR 0013, as WT).
        let fill = self.tab_fill(i, active, hot);
        if active || hot || fill.is_some() {
            let radius = self.layout.unit * 0.75;
            let color = fill.unwrap_or(if active {
                self.theme.active
            } else {
                self.theme.hover
            });
            rounded_top(&mut self.instances, clip, rect, radius, color);
            if active {
                let radius = self.layout.unit * 7.0 / 12.0;
                let width = self.layout.unit * 5.0 / 12.0;
                for y in 0..radius as u32 {
                    let dy = y as f32 + 0.5;
                    let extent =
                        (radius - libm::sqrtf((radius * radius - dy * dy).max(0.0))).min(width);
                    let top = rect.y + rect.height - radius + y as f32;
                    quad(
                        &mut self.instances,
                        clip,
                        Rect::new(rect.x - extent, top, extent, 1.0),
                        color,
                        None,
                    );
                    quad(
                        &mut self.instances,
                        clip,
                        Rect::new(rect.right(), top, extent, 1.0),
                        color,
                        None,
                    );
                }
            }
        } else {
            let adjacent = [i.checked_sub(1), i.checked_add(1)]
                .into_iter()
                .flatten()
                .any(|n| {
                    self.model.get(n).is_some_and(|t| t.2)
                        || self.hover == Hit::Tab(n)
                        || self.hover == Hit::Close(n)
                        || self.tab_color(n).is_some()
                });
            if !adjacent {
                quad(
                    &mut self.instances,
                    clip,
                    Rect::new(
                        rect.right() + self.layout.gap * 0.5,
                        rect.y + 7.0,
                        1.0,
                        (rect.height - 12.0).max(0.0),
                    ),
                    self.theme.hover,
                    None,
                );
            }
        }
        let foreground = fill.map_or(
            if active {
                self.theme.active_foreground
            } else if hot {
                self.theme.hover_foreground
            } else {
                self.theme.foreground
            },
            v7_core::tab_strip::readable_on,
        );
        if let Some((mark, line)) = self.mark(i, rect, rect.y + rect.height) {
            let ((x, width), (fill_x, fill_width)) = mark_spans(line.x, line.width, mark);
            let track = core::array::from_fn(|c| {
                ((u16::from(mark.color[c]) + 3 * u16::from(self.theme.background[c])) / 4) as u8
            });
            let row = |x, width| Rect::new(x, line.y, width, line.height);
            quad(&mut self.instances, clip, row(x, width), track, None);
            quad(
                &mut self.instances,
                clip,
                row(fill_x, fill_width),
                mark.color,
                None,
            );
        }
        let space = self.icon_space(i);
        self.draw_profile(i, rect, rect.y + rect.height * 0.5, clip);
        let Some(tab) = self.tabs.get(i) else {
            return;
        };
        let text_clip = Rect::new(
            rect.x + 6.0 + space,
            rect.y,
            (rect.width - self.layout.button - 8.0 - space).max(0.0),
            rect.height,
        );
        for glyph in &tab.glyphs {
            let r = glyph.rect;
            let color = if glyph.color[3] < 0.0 {
                COLOR_ARTWORK
            } else {
                rgba(foreground)
            };
            quad_rgba(
                &mut self.instances,
                intersect(clip, text_clip),
                Rect::new(
                    rect.x + self.layout.unit * 0.5 + space + r[0],
                    rect.y + r[1],
                    r[2],
                    r[3],
                ),
                color,
                Some(glyph.uv),
            );
        }
        if active || hot {
            if self.hover == Hit::Close(i) {
                rounded_close(
                    &mut self.instances,
                    clip,
                    Rect::new(
                        rect.right() - self.layout.button,
                        rect.y + rect.height * 0.05,
                        self.layout.button,
                        rect.height * 0.9,
                    ),
                    self.layout.unit * 7.0 / 12.0,
                    fill.map_or(self.theme.hover, |fill| {
                        profiles::blend(fill, foreground, 0.22)
                    }),
                );
            }
            icon(
                &mut self.instances,
                clip,
                Rect::new(
                    rect.right() - self.layout.button,
                    rect.y,
                    self.layout.button,
                    rect.height,
                ),
                '×',
                foreground,
                self.layout.unit,
            );
        }
    }
}
fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect::new(
        x,
        y,
        (a.right().min(b.right()) - x).max(0.0),
        (a.y + a.height).min(b.y + b.height).max(y) - y,
    )
}
fn rgba(color: [u8; 3]) -> [f32; 4] {
    [
        f32::from(color[0]) / 255.0,
        f32::from(color[1]) / 255.0,
        f32::from(color[2]) / 255.0,
        1.0,
    ]
}
fn quad(out: &mut Vec<Instance>, clip: Rect, rect: Rect, color: [u8; 3], uv: Option<[f32; 4]>) {
    quad_rgba(out, clip, rect, rgba(color), uv);
}
/// `quad` with a ready instance colour: opaque tint or `COLOR_ARTWORK`.
fn quad_rgba(
    out: &mut Vec<Instance>,
    clip: Rect,
    rect: Rect,
    color: [f32; 4],
    uv: Option<[f32; 4]>,
) {
    let r = intersect(clip, rect);
    if r.width <= 0.0 || r.height <= 0.0 {
        return;
    }
    let uv = uv.map_or([0.5 / 2048.0; 4], |u| {
        [
            u[0] + (u[2] - u[0]) * (r.x - rect.x) / rect.width,
            u[1] + (u[3] - u[1]) * (r.y - rect.y) / rect.height,
            u[0] + (u[2] - u[0]) * (r.right() - rect.x) / rect.width,
            u[1] + (u[3] - u[1]) * (r.y + r.height - rect.y) / rect.height,
        ]
    });
    out.push(Instance {
        rect: [r.x, r.y, r.right(), r.y + r.height],
        uv,
        color,
    });
}
/// A one-pixel glyph centred on `rect`: on its middle pixel, or right of
/// and below its middle when that falls on a pixel edge.
fn icon(out: &mut Vec<Instance>, clip: Rect, rect: Rect, symbol: char, color: [u8; 3], unit: f32) {
    let cx = libm::floorf(rect.x + rect.width * 0.5);
    let cy = libm::floorf(rect.y + rect.height * 0.5);
    let radius = (unit / 3.0) as i32;
    for n in -radius..=radius {
        let n = n as f32;
        let (x, y) = match symbol {
            '×' => (cx + n, cy + n),
            '‹' => (cx + n.abs() * 0.6 - 1.0, cy + n),
            '›' => (cx - n.abs() * 0.6 + 1.0, cy + n),
            _ => (cx + n, cy),
        };
        quad(out, clip, Rect::new(x, y, 1.0, 1.0), color, None);
        if symbol == '×' {
            quad(out, clip, Rect::new(cx + n, cy - n, 1.0, 1.0), color, None);
        }
        if symbol == '+' {
            quad(out, clip, Rect::new(cx, cy + n, 1.0, 1.0), color, None);
        }
    }
}

fn rounded_top(out: &mut Vec<Instance>, clip: Rect, rect: Rect, radius: f32, color: [u8; 3]) {
    for y in 0..rect.height as u32 {
        let dy = (radius - y as f32 - 0.5).max(0.0);
        let inset = if dy > 0.0 {
            radius - libm::sqrtf((radius * radius - dy * dy).max(0.0))
        } else {
            0.0
        };
        quad(
            out,
            clip,
            Rect::new(
                rect.x + inset,
                rect.y + y as f32,
                (rect.width - 2.0 * inset).max(0.0),
                1.0,
            ),
            color,
            None,
        );
    }
}

fn rounded_close(out: &mut Vec<Instance>, clip: Rect, rect: Rect, radius: f32, color: [u8; 3]) {
    for y in 0..rect.height as u32 {
        let distance = (y as f32 + 0.5).min(rect.height - y as f32 - 0.5);
        let dy = (radius - distance).max(0.0);
        let inset = radius - libm::sqrtf((radius * radius - dy * dy).max(0.0));
        quad(
            out,
            clip,
            Rect::new(
                rect.x + inset,
                rect.y + y as f32,
                (rect.width - 2.0 * inset).max(0.0),
                1.0,
            ),
            color,
            None,
        );
    }
}
