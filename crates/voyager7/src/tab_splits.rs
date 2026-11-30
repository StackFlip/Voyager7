//! Ghostty's split actions on a tab, focus between splits, mouse routing to
//! the split under the pointer, and drawing every visible split
//! (build/fixes/splits/DESIGN.md).
use super::super::{Presentation, Session, Vec, platform};
use super::{Surface, Tab, Tabs};
use v7_core::bindings::Action;
use v7_core::split_tree::{Direction, Metrics, Rect, SPLITS_MAX, auto_direction};

/// The shortest gap between animation frames: 60 per second.
const ANIMATION_FRAME_MS: u32 = 16;

/// Divider and drag margin (1 and 3 logical pixels, Ghostty's GTK separator
/// and macOS hit box), and the smallest pane: one cell and its padding.
pub(super) fn metrics(scene: &Presentation) -> Result<Metrics, ()> {
    let dpi = u32::from(scene.dpi);
    let scale = |logical: u32| (logical * dpi + 48) / 96;
    let cell_width = u32::try_from(scene.geometry.cell_width_px().0).map_err(|_| ())?;
    let cell_height = u32::try_from(scene.geometry.cell_height_px().0).map_err(|_| ())?;
    let padding = super::super::padding(&scene.settings, scene.dpi);
    Ok(Metrics {
        divider: scale(1).max(1),
        margin: scale(3),
        min_width: cell_width + padding.horizontal(),
        min_height: cell_height + padding.vertical(),
    })
}
fn size(rect: Rect) -> Result<(u32, u32), ()> {
    Ok((
        u32::try_from(rect.width()).map_err(|_| ())?,
        u32::try_from(rect.height()).map_err(|_| ())?,
    ))
}
/// The size splits and new surfaces are sized in: the terminal area, else,
/// while minimized (a 0x0 client), the area last laid out, which a restore
/// brings back.
pub(super) fn layout_size(
    window: &platform::Window,
    scene: &Presentation,
) -> Result<(u32, u32), ()> {
    let size = window.client_size().map_err(|_| ())?;
    Ok(if size.0 == 0 || size.1 == 0 {
        scene.terminal_size()
    } else {
        size
    })
}
fn rect(size: (u32, u32)) -> Result<Rect, ()> {
    Ok(Rect {
        left: 0,
        top: 0,
        right: i32::try_from(size.0).map_err(|_| ())?,
        bottom: i32::try_from(size.1).map_err(|_| ())?,
    })
}
impl Tabs {
    /// The terminal area as a rectangle; empty while minimized.
    fn area(window: &platform::Window) -> Result<Rect, ()> {
        rect(window.client_size().map_err(|_| ())?)
    }
    /// Split actions and `close_surface`; false when nothing changed.
    pub(super) fn split_action(
        &mut self,
        action: Action,
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
    ) -> Result<bool, ()> {
        let area = rect(layout_size(window, scene)?)?;
        let metrics = metrics(scene)?;
        let preserve = scene.settings.splits.preserve_zoom_navigation;
        let active = self.active;
        let Some(tab) = self.items.get_mut(active) else {
            return Ok(false);
        };
        match action {
            Action::NewSplit(direction) => {
                return self.new_split(direction, window, scene, session);
            }
            Action::GotoSplit(goto) => {
                let Some(target) = tab.tree.goto(tab.focused, goto) else {
                    return Ok(false);
                };
                if tab.tree.zoomed().is_some() {
                    // Navigation unzooms unless `split-preserve-zoom = navigation`.
                    tab.tree.zoom(preserve.then_some(target));
                    tab.focused = target;
                    self.capture = true;
                } else {
                    self.focus(scene, target)?;
                }
            }
            Action::ToggleSplitZoom => {
                if !tab.tree.is_split() {
                    return Ok(false);
                }
                let zoom = tab.tree.zoomed().is_none().then_some(tab.focused);
                tab.tree.zoom(zoom);
                self.capture = true;
            }
            Action::ResizeSplit(direction, amount) => {
                if !tab
                    .tree
                    .resize(tab.focused, direction, amount, area, metrics)
                {
                    return Ok(false);
                }
            }
            Action::EqualizeSplits => {
                if !tab.tree.is_split() {
                    return Ok(false);
                }
                tab.tree.equalize();
            }
            Action::CloseSurface => {
                let id = tab.focused;
                self.close_surface(active, id);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    /// `new_split`: a new surface beside the focused one, focused, in its
    /// working directory (`split-inherit-working-directory`) and at its
    /// font size (GTK's `setParent`). While minimized it is sized in the
    /// area the restore brings back.
    fn new_split(
        &mut self,
        direction: Option<Direction>,
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
    ) -> Result<bool, ()> {
        let area = rect(layout_size(window, scene)?)?;
        let metrics = metrics(scene)?;
        let inherit = scene.settings.splits.inherit_directory;
        let Some(tab) = self.items.get_mut(self.active) else {
            return Ok(false);
        };
        if tab.tree.count() >= SPLITS_MAX {
            platform::debug("Voyager7: this tab has the most splits it can hold\n");
            return Ok(false);
        }
        tab.lay_out(area, metrics);
        let pane = tab.panes.rect(tab.focused).unwrap_or(area);
        let (width, height) = size(pane)?;
        let direction = direction.unwrap_or_else(|| auto_direction(width, height));
        let Some(focused) = tab.surface() else {
            return Ok(false);
        };
        let cwd = inherit.then(|| focused.cwd()).flatten();
        let font_size = focused.font_size;
        // Where the new pane will be: its size gives the Backend's first grid.
        let Some(new_pane) = tab.tree.new_pane(tab.focused, direction, area, metrics) else {
            return Ok(false);
        };
        let new_size = size(new_pane)?;
        let session = Session {
            cwd: cwd.as_deref().or(session.cwd),
            ..session
        };
        let Ok(surface) = Surface::new(window, scene, session, font_size, new_size) else {
            self.launch_failed(Action::NewSplit(Some(direction)), session);
            return Ok(false);
        };
        let id = surface.id;
        if !tab.tree.split(tab.focused, direction, id) {
            return Ok(false);
        }
        tab.surfaces.push(surface);
        tab.focused = id;
        self.capture = true;
        Ok(true)
    }
    /// Close one surface of tab `index`: its split goes and focus moves to
    /// the previous split, else the next (GTK); the last one closes the tab.
    pub(super) fn close_surface(&mut self, index: usize, id: u64) {
        let Some(tab) = self.items.get_mut(index) else {
            return;
        };
        if let Some(next) = tab.tree.remove(id) {
            tab.surfaces.retain(|s| s.id != id);
            if tab.focused == id {
                tab.focused = next;
            }
            if index == self.active {
                self.capture = true;
            }
        } else if tab.tree.contains(id) {
            self.close(index);
        }
    }
    /// Move focus within the active tab: the two drawings swap places, the
    /// new one undimmed, the old one dimmed; neither is rebuilt.
    pub(super) fn focus(&mut self, scene: &mut Presentation, id: u64) -> Result<(), ()> {
        let Some(tab) = self.items.get_mut(self.active) else {
            return Ok(());
        };
        if tab.focused == id || !tab.tree.contains(id) {
            return Ok(());
        }
        let old = tab.focused;
        tab.focused = id;
        let Some(mut view) = tab.find_mut(id).and_then(|s| s.view.take()) else {
            self.capture = true;
            return Ok(());
        };
        scene.swap_view(&mut view)?;
        scene.dim_shown(None)?;
        let dim = scene.dim_color();
        scene.swap_view(&mut view)?;
        scene.dim_shown(dim)?;
        scene.swap_view(&mut view)?;
        if let Some(surface) = tab.find_mut(old) {
            surface.view = Some(view);
            surface.dirty = true;
        }
        scene.pointer_origin = tab.panes.rect(id).map_or((0, 0), |r| (r.left, r.top));
        if let Some(surface) = tab.find_mut(id)
            && let Some(inspector) = &mut surface.input.inspector
        {
            inspector.last.clear();
            inspector.refresh = 0;
        }
        Ok(())
    }
}
impl Tabs {
    /// Place the active tab's panes as renderer layers. A new set of
    /// visible surfaces needs new drawings (`rebuild`); moved panes only
    /// move their layers.
    pub(super) fn place(&mut self, scene: &mut Presentation) -> Result<bool, ()> {
        let Some(tab) = self.items.get(self.active) else {
            return Ok(false);
        };
        let panes = &tab.panes.panes;
        let same = self.placed.len() == panes.len()
            && self.placed.iter().zip(panes).all(|(p, q)| p.0 == q.id);
        if !same {
            self.capture = true;
            return Ok(true);
        }
        if self.placed.iter().zip(panes).all(|(p, q)| p.1 == q.rect) {
            return Ok(false);
        }
        for (placed, pane) in self.placed.iter_mut().zip(panes) {
            placed.1 = pane.rect;
        }
        let rects: Vec<Rect> = panes.iter().map(|p| p.rect).collect();
        scene.place(&rects)?;
        Ok(true)
    }
    /// Draw the active tab anew: a tab switch, a new split, a closed one or
    /// a zoom. The focused surface's drawing is captured into the
    /// Presentation; every other visible surface gets its own View.
    pub(super) fn rebuild(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
    ) -> Result<(), ()> {
        self.capture = false;
        let area = Self::area(window)?;
        let metrics = metrics(scene)?;
        let active = self.active;
        // While minimized or in a live resize, only the focused surface is
        // captured; the layers are placed once the area is known.
        let laid = area.right > 0 && area.bottom > 0 && !window.sizing();
        if laid {
            scene.target(size(area)?)?;
        }
        for (index, tab) in self.items.iter_mut().enumerate() {
            if index == active && laid {
                tab.lay_out(area, metrics);
            }
            for surface in &mut tab.surfaces {
                surface.view = None;
            }
        }
        let Some(tab) = self.items.get_mut(active) else {
            return Ok(());
        };
        self.placed.clear();
        let visible = laid && !tab.panes.panes.is_empty();
        if visible {
            self.placed
                .extend(tab.panes.panes.iter().map(|p| (p.id, p.rect)));
        }
        let focused_layer = tab
            .panes
            .panes
            .iter()
            .position(|p| p.id == tab.focused)
            .unwrap_or(0);
        if visible {
            let rects: Vec<Rect> = tab.panes.panes.iter().map(|p| p.rect).collect();
            scene.layer = focused_layer;
            scene.place(&rects)?;
        }
        scene.defer_paint = true;
        let result = Self::rebuild_tab(tab, window, scene, session, visible);
        scene.defer_paint = false;
        result
    }
    fn rebuild_tab(
        tab: &mut Tab,
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        visible: bool,
    ) -> Result<(), ()> {
        let focused = tab.focused;
        let Tab {
            surfaces, panes, ..
        } = tab;
        let surface = surfaces.iter_mut().find(|s| s.id == focused).ok_or(())?;
        if let Some(inspector) = &mut surface.input.inspector {
            inspector.last.clear();
            inspector.refresh = 0;
        }
        window.render_hold_timer(surface.terminal.mode(2026));
        scene.capture(surface, session)?;
        scene.dim_shown(None)?;
        if !visible || panes.panes.len() <= 1 {
            return Ok(());
        }
        let dim = scene.dim_color();
        for (layer, pane) in panes.panes.iter().enumerate() {
            if pane.id == focused {
                continue;
            }
            let Some(surface) = surfaces.iter_mut().find(|s| s.id == pane.id) else {
                continue;
            };
            let view = scene.build_view(
                &mut surface.terminal,
                surface.mouse.selection,
                (surface.font_size, surface.font.clone()),
                (size(pane.rect)?, layer),
                session.sprites,
                dim,
            )?;
            surface.view = Some(view);
            surface.dirty = true;
            // Its search highlights, as the next pass computed them.
            surface.search.touch();
        }
        Ok(())
    }
    /// Present every visible split of the active tab, then paint once.
    pub(super) fn present(
        &mut self,
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        changed: bool,
        exposed: bool,
    ) -> Result<u64, ()> {
        let Some(tab) = self.items.get_mut(self.active) else {
            return Ok(0);
        };
        let focused = tab.focused;
        let Tab {
            surfaces, panes, ..
        } = tab;
        scene.defer_paint = true;
        let mut builds = 0;
        let mut holding = false;
        let mut wake = None::<u32>;
        let mut result = Ok(());
        for pane in &panes.panes {
            let Some(surface) = surfaces.iter_mut().find(|s| s.id == pane.id) else {
                continue;
            };
            let presented = present_one(
                surface,
                pane.rect,
                pane.id == focused,
                (window, &mut *scene, session),
                (changed, exposed),
            );
            match presented {
                Ok((count, due)) => {
                    builds += count;
                    if let Some(due) = due {
                        wake = Some(wake.map_or(due, |w| w.min(due)));
                    }
                }
                Err(()) => result = Err(()),
            }
            holding |= surface.terminal.mode(2026);
        }
        scene.defer_paint = false;
        if holding {
            window.render_hold_timer(true);
        }
        if let Some(delay) = wake {
            window.wake(delay);
        }
        result?;
        scene.paint_deferred()?;
        Ok(builds)
    }
    /// The focused split's pane origin in terminal-area pixels.
    pub(super) fn focused_origin(&self) -> (i32, i32) {
        self.tab()
            .and_then(|t| t.panes.rect(t.focused))
            .map_or((0, 0), |r| (r.left, r.top))
    }
    /// The focused split's cursor cell in terminal-area pixels.
    pub(super) fn caret(&self, scene: &Presentation) -> Option<v7_core::PhysicalRect> {
        let tab = self.tab()?;
        let pane = tab.panes.rect(tab.focused).unwrap_or_default();
        let cell = scene.caret_cell()?;
        let (x, y) = (pane.left, pane.top);
        Some(v7_core::PhysicalRect {
            left: v7_core::PhysicalPx(cell.left.0 + x),
            top: v7_core::PhysicalPx(cell.top.0 + y),
            right: v7_core::PhysicalPx(cell.right.0 + x),
            bottom: v7_core::PhysicalPx(cell.bottom.0 + y),
        })
    }
    /// After a DECCOLM window resize, keep each visible surface's grid: the
    /// new pane sizes are recorded without resizing their Backends.
    pub(super) fn keep_grids(
        &mut self,
        window: &platform::Window,
        scene: &mut Presentation,
    ) -> Result<(), ()> {
        let area = Self::area(window)?;
        if area.right <= 0 || area.bottom <= 0 || window.sizing() {
            return Ok(());
        }
        let metrics = metrics(scene)?;
        for tab in &mut self.items {
            tab.lay_out(area, metrics);
            let Tab {
                panes, surfaces, ..
            } = tab;
            for pane in &panes.panes {
                let Some(surface) = surfaces.iter_mut().find(|s| s.id == pane.id) else {
                    continue;
                };
                let pane_size = size(pane.rect)?;
                let grid = super::resized_grid(
                    pane_size.0,
                    pane_size.1,
                    scene.geometry_for(surface.font_size, surface.font.as_ref())?,
                    super::super::padding(&scene.settings, scene.dpi),
                )?;
                surface.viewport = Some((pane_size, grid));
            }
        }
        Ok(())
    }
}
/// The pointer in `rect`'s pixels, None when it is outside `rect`.
fn pane_pointer(window: &platform::Window, rect: Rect) -> Option<(i32, i32)> {
    window
        .pointer()
        .filter(|(x, y)| rect.contains(*x, *y))
        .map(|(x, y)| (x - rect.left, y - rect.top))
}
/// Present one visible surface: the focused one through the Presentation
/// directly, another by swapping its View in for the call. Its search
/// advances and its highlights follow; returns the builds and when the
/// search or an image animation wants another pass.
fn present_one(
    surface: &mut Surface,
    rect: Rect,
    focused: bool,
    target: (&platform::Window, &mut Presentation, Session<'_>),
    flags: (bool, bool),
) -> Result<(u64, Option<u32>), ()> {
    let (window, scene, session) = target;
    let (changed, exposed) = flags;
    let pane = size(rect)?;
    let mut dirty = changed || surface.dirty;
    if dirty {
        surface.search.touch();
    }
    let mut wake = surface.search.pass(&mut surface.terminal);
    // Kitty animations: libghostty keeps the frames and this plays them, one
    // wake per due frame, never faster than ANIMATION_FRAME_MS (ADR 0017).
    let now = platform::fonts::milliseconds();
    if let Some(next) = surface.terminal.animate(now) {
        dirty = true;
        let due = u32::try_from(next.saturating_sub(now))
            .unwrap_or(u32::MAX)
            .max(ANIMATION_FRAME_MS);
        wake = Some(wake.map_or(due, |w| w.min(due)));
    }
    let pass = crate::scrollbar::Pass {
        mode: scene.settings.scrollbar,
        pane,
        pointer: pane_pointer(window, rect),
        changed: dirty,
        now,
        dpi: scene.dpi,
    };
    let bar = &mut surface.mouse.scrollbar;
    if let Some(due) = bar.observe(pass, &mut surface.terminal, &mut surface.search) {
        wake = Some(wake.map_or(due, |w| w.min(due)));
    }
    let mut view = if focused {
        None
    } else {
        let Some(mut view) = surface.view.take() else {
            return Ok((0, wake));
        };
        scene.swap_view(&mut view)?;
        Some(view)
    };
    if let Some(cells) = surface.search.take_cells() {
        scene.search_highlights(cells);
    }
    let presented = if surface
        .hold
        .active(&mut surface.terminal, window, &mut dirty)?
    {
        Ok(0)
    } else {
        scene.present_changes(
            pane,
            &mut surface.terminal,
            &mut surface.mouse,
            session,
            dirty,
            (exposed, focused && window.focused()),
        )
    };
    if let Some(mut view) = view.take() {
        scene.swap_view(&mut view)?;
        surface.view = Some(view);
        surface.dirty = false;
    } else if window.focused()
        && let Some(due) = scene.blink_due()
    {
        wake = Some(wake.map_or(due, |w| w.min(due)));
    }
    Ok((presented?, wake))
}
impl Tabs {
    /// A drop from another program: the split under it takes focus, as a
    /// click would, and pastes the dropped paths written for its shell (or
    /// the dropped text) as a paste of the clipboard would be.
    pub(super) fn drop_in(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
    ) -> Result<bool, ()> {
        let Some(dropped) = window.take_drop() else {
            return Ok(false);
        };
        let (x, y) = dropped.point;
        let under = self
            .items
            .get(self.active)
            .and_then(|tab| tab.panes.pane_at(x, y));
        if let Some(target) = under {
            self.focus(scene, target)?;
        }
        let profiles = scene.settings.profiles();
        let Some(surface) = self.surface_mut() else {
            return Ok(false);
        };
        let text = match dropped.content {
            platform::DropContent::Text(text) => Ok(text),
            platform::DropContent::Paths(paths) => {
                let style = surface
                    .profile
                    .as_deref()
                    .and_then(|key| profiles.find(key))
                    .and_then(|profile| profile.path_style.clone())
                    .unwrap_or_else(|| surface.path_style.clone());
                v7_core::drop_paths::format(&paths, &style).map_err(refused)
            }
        };
        let pasted = text.and_then(|text| {
            surface.input.backend.as_mut().map_or(Ok(false), |backend| {
                crate::backend::paste_text(
                    window,
                    backend,
                    &surface.terminal,
                    &surface.input.settings,
                    text.into_bytes(),
                )
            })
        });
        if let Err(error) = pasted {
            // Shown with the paste failures (`Presentation::paste_failed`).
            surface.mouse.paste_failure = Some(error);
        }
        Ok(true)
    }
    /// Mouse input with splits: drag a divider, or give the event, in its
    /// pane's pixels, to the split under the pointer (the split a button
    /// went down in keeps a drag). A press focuses its split; motion does
    /// too with `focus-follows-mouse`. An unfocused split handles its own
    /// event here; the focused split's goes on to `Presentation::input`.
    pub(super) fn route_pointer(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
    ) -> Result<bool, ()> {
        let Some(mut event) = window.mouse else {
            return Ok(false);
        };
        let follow = scene.settings.splits.follow_mouse && window.focused();
        let metrics = metrics(scene)?;
        let Some(tab) = self.items.get_mut(self.active) else {
            return Ok(false);
        };
        let press = event.action == 0 && event.wheel == 0;
        if let Some(moved) = divider_pointer(&mut self.drag, tab, window, metrics) {
            window.mouse = None;
            return Ok(moved);
        }
        let under = tab.panes.pane_at(event.x, event.y);
        let captured = (event.pressed && !press) || event.action == 1;
        let target = if captured {
            self.pointer.or(under)
        } else {
            under
        };
        if press {
            self.pointer = target;
        } else if !event.pressed {
            self.pointer = None;
        }
        let Some(target) = target else {
            window.mouse = None;
            return Ok(false);
        };
        let rect = tab.panes.rect(target).unwrap_or_default();
        event.x -= rect.left;
        event.y -= rect.top;
        window.mouse = Some(event);
        if target == tab.focused {
            return Ok(false);
        }
        if press || (follow && event.action == 2 && !event.pressed) {
            self.focus(scene, target)?;
            return Ok(true);
        }
        let Some(surface) = tab.find_mut(target) else {
            window.mouse = None;
            return Ok(false);
        };
        let Some(mut view) = surface.view.take() else {
            window.mouse = None;
            return Ok(false);
        };
        scene.swap_view(&mut view)?;
        let handled = scene.pointer_only(
            &mut surface.mouse,
            window,
            &mut surface.terminal,
            &mut surface.input,
        );
        scene.swap_view(&mut view)?;
        surface.view = Some(view);
        window.mouse = None;
        surface.dirty |= handled?;
        Ok(true)
    }
}
/// A divider under the pointer or being dragged takes the event: the
/// resize pointer, a press starts a drag, motion moves the divider. Some
/// with whether the layout moved; None when the event is the terminal's.
fn divider_pointer(
    drag: &mut Option<v7_core::split_tree::Divider>,
    tab: &mut Tab,
    window: &platform::Window,
    metrics: Metrics,
) -> Option<bool> {
    let event = window.mouse?;
    let press = event.action == 0 && event.wheel == 0;
    if let Some(divider) = *drag {
        if event.action == 1 && !event.pressed {
            *drag = None;
        } else if event.pressed {
            tab.tree.drag(&divider, event.x, event.y, metrics);
        }
        return Some(true);
    }
    let divider = (!event.pressed || press)
        .then(|| tab.panes.divider_at(event.x, event.y).copied())
        .flatten();
    window.split_pointer(divider.map(|d| d.layout == v7_core::split_tree::Layout::Horizontal));
    let divider = divider?;
    if press && event.button == 1 {
        *drag = Some(divider);
    }
    Some(false)
}
/// A tab with several visible splits as its thumbnail shows it: each pane
/// drawn on its own layer of the offscreen target. The active tab replays
/// its drawings; a background tab's are drawn fresh, cursors hollow.
pub(super) fn tab_bitmap(
    tab: &mut Tab,
    active: bool,
    scene: &mut Presentation,
    offscreen: &mut super::super::thumbnails::Offscreen,
    session: Session<'_>,
) -> Option<(Vec<u8>, [u8; 3])> {
    let target = scene.terminal_size();
    let dim = scene.dim_color();
    if active {
        let Tab {
            panes,
            surfaces,
            focused,
            ..
        } = tab;
        let mut frames = Vec::with_capacity(panes.panes.len());
        for pane in &panes.panes {
            if pane.id == *focused {
                frames.push((pane.rect, &scene.frame));
            } else {
                let view = surfaces.iter().find(|s| s.id == pane.id)?.view.as_ref()?;
                frames.push((pane.rect, view.frame()));
            }
        }
        let renderer = offscreen.target(target)?;
        return Some((scene.draw_tab(renderer, &frames)?, scene.screen.background));
    }
    let mut built = Vec::with_capacity(tab.panes.panes.len());
    let mut background = scene.settings.colors.background;
    let focused = tab.focused;
    for pane in &tab.panes.panes {
        let surface = tab.surfaces.iter_mut().find(|s| s.id == pane.id)?;
        let (frame, color) = scene.thumbnail_frame(
            &mut surface.terminal,
            (surface.font_size, surface.font.clone()),
            surface.mouse.selection,
            (size(pane.rect).ok()?, session.sprites),
            (pane.id != focused).then_some(dim).flatten(),
        )?;
        if pane.id == focused {
            background = color;
        }
        built.push((pane.rect, frame));
    }
    let frames: Vec<_> = built.iter().map(|(rect, frame)| (*rect, frame)).collect();
    let renderer = offscreen.target(target)?;
    Some((scene.draw_tab(renderer, &frames)?, background))
}

/// Why a drop pasted nothing, for its notice.
fn refused(refused: v7_core::drop_paths::Refused) -> alloc::string::String {
    match refused {
        v7_core::drop_paths::Refused::TooMany => alloc::format!(
            "Nothing was pasted: Voyager7 pastes at most {} dropped items.",
            v7_core::drop_paths::DROPPED_ITEMS_MAX
        ),
        v7_core::drop_paths::Refused::Unquotable => {
            "Nothing was pasted: a dropped name cannot be quoted safely for this shell.".into()
        }
    }
}
