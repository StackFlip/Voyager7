//! Tabs dragged between windows. A tab torn out of a strip (or a window's
//! only tab) rides in a window that follows the pointer (`platform::Carry`).
//! While it hovers a window's strip or caption, that strip opens the slot
//! and shows itself if hidden, and the carrier steps off screen so the slot
//! is visible (Chrome hides its dragged window the same way). Released there, the tab joins that window;
//! with Ctrl it is copied instead: the original stays and a new tab starts
//! there like `new_tab`, in the source tab's working directory when
//! `tab-inherit-working-directory` (a new window: `window-…`) allows.
use super::{
    FontSize, LiveWindow, Session, String, Surface, Tab, Vec, open_window, platform, rehome,
};
use v7_core::bindings::Action;

/// A top-level window, as `platform::Window::handle` gives it.
pub(super) type Handle = *mut core::ffi::c_void;
/// A window carrying a dragged tab, the client point the pointer holds, and
/// a torn-off tab's old window and index.
pub(super) type Drag = (Handle, (i32, i32), Option<(Handle, usize)>);

/// Follow the carried tab's latest event; false once the drag is over.
pub(super) fn follow(windows: &mut Vec<LiveWindow>, drag: Drag, session: Session<'_>) -> bool {
    let Some(event) = windows
        .iter_mut()
        .find(|w| w.window.handle() == drag.0)
        .map(|w| w.window.take_carry())
    else {
        hover(windows, drag.0, None);
        return false;
    };
    match event {
        None => true,
        Some(platform::Carry::Move { x, y, .. }) => {
            // Over a strip the carrier steps aside so the opened slot shows.
            let over = hover(windows, drag.0, Some((x, y))).is_some();
            if let Some(w) = windows.iter_mut().find(|w| w.window.handle() == drag.0) {
                w.window.carry_park(over);
            }
            true
        }
        Some(platform::Carry::Drop { x, y, copy }) => {
            let target = hover(windows, drag.0, Some((x, y)));
            hover(windows, drag.0, None);
            drop(windows, drag, target, copy.then_some((x, y)), session);
            false
        }
        Some(platform::Carry::Cancel) => {
            hover(windows, drag.0, None);
            // The platform put a carried window back; a torn tab goes home.
            if let Some((home, index)) = drag.2 {
                let to = windows.iter().position(|w| w.window.handle() == home);
                move_tab(windows, drag.0, to.map(|to| (to, index)), session);
            }
            false
        }
    }
}

/// Tell every other window whether the tab hovers it at `point`; the window
/// under it and the slot there, if any.
fn hover(
    windows: &mut [LiveWindow],
    dragged: Handle,
    point: Option<(i32, i32)>,
) -> Option<(usize, usize)> {
    let below = point.and_then(|(x, y)| {
        let carrier = windows.iter().find(|w| w.window.handle() == dragged)?;
        Some(carrier.window.window_below(x, y))
    });
    let mut target = None;
    for (i, w) in windows.iter_mut().enumerate() {
        let handle = w.window.handle();
        if handle != dragged {
            let over = point.filter(|_| below == Some(handle));
            if let Some(slot) = w.window.tab_hover(over) {
                target = Some((i, slot));
            }
        }
    }
    target
}

/// The working directory a copy of the carried tab starts in.
fn source_cwd(windows: &[LiveWindow], dragged: Handle, inherit: bool) -> Option<String> {
    windows
        .iter()
        .find(|w| w.window.handle() == dragged)
        .filter(|_| inherit)
        .and_then(|w| w.tabs.tab())
        .and_then(Tab::surface)
        .and_then(Surface::cwd)
}

fn drop(
    windows: &mut Vec<LiveWindow>,
    drag: Drag,
    target: Option<(usize, usize)>,
    copy: Option<(i32, i32)>,
    session: Session<'_>,
) {
    let (dragged, grab, home) = drag;
    let Some(from) = windows.iter().position(|w| w.window.handle() == dragged) else {
        return;
    };
    let target = target.filter(|(to, _)| *to != from);
    let Some((x, y)) = copy else {
        move_tab(windows, dragged, target, session);
        return;
    };
    let settings = windows.get(from).map(|w| w.scene.settings.clone());
    let Some(settings) = settings else {
        return;
    };
    if let Some((to, slot)) = target {
        let cwd = source_cwd(windows, dragged, settings.tab_inherit);
        if let Some(w) = windows.get_mut(to) {
            new_tab(w, slot, cwd.as_deref(), session);
            w.window.activate();
        }
    } else if home.is_some() {
        // A torn-off window keeps the copy where it was dropped.
        let cwd = source_cwd(windows, dragged, settings.window_inherit);
        if let Some(w) = windows.get_mut(from) {
            new_tab(w, 1, cwd.as_deref(), session);
        }
    } else {
        // A window's only tab: the copy opens a window of its own there.
        let cwd = source_cwd(windows, dragged, settings.window_inherit);
        let font = windows
            .get(from)
            .and_then(|w| w.tabs.tab())
            .and_then(Tab::surface)
            .map(|s| s.font_size);
        let font = FontSize::inherit(font, settings.font_inherit, settings.font.size);
        platform::place_next_window(x - grab.0, y - grab.1);
        match open_window(
            Session {
                cwd: cwd.as_deref().or(session.cwd),
                ..session
            },
            Some(settings),
            Some(font),
        ) {
            Ok(window) => windows.push(window),
            Err(()) => platform::debug("Voyager7: the tab's copy could not open a window\n"),
        }
    }
    // The original stays: a torn tab goes home, a carried window goes back.
    if let Some((home, index)) = home {
        let to = windows.iter().position(|w| w.window.handle() == home);
        move_tab(windows, dragged, to.map(|to| (to, index)), session);
    } else if let Some(w) = windows.get(from) {
        w.window.carry_back();
    }
}

/// Move the carried window's first tab into window `to` at `slot`; the
/// emptied window closes on the next pass.
fn move_tab(
    windows: &mut [LiveWindow],
    dragged: Handle,
    target: Option<(usize, usize)>,
    session: Session<'_>,
) {
    let Some((to, slot)) = target else {
        return;
    };
    let tab = windows
        .iter_mut()
        .find(|w| w.window.handle() == dragged)
        .and_then(|w| w.tabs.take(0));
    let (Some(mut tab), Some(w)) = (tab, windows.get_mut(to)) else {
        return;
    };
    rehome(&mut tab, &w.window, &w.scene, session);
    let slot = slot.min(w.tabs.items.len());
    w.tabs.items.insert(slot, tab);
    w.tabs.active = slot;
    w.tabs.capture = true;
    w.changed = true;
    w.window.activate();
}

/// A new tab at `at` in `w`, started like `new_tab` in `cwd` (else the
/// configured working directory).
pub(super) fn new_tab(w: &mut LiveWindow, at: usize, cwd: Option<&str>, session: Session<'_>) {
    let session = Session {
        cwd: cwd.or(session.cwd),
        ..session
    };
    let count = w.tabs.items.len();
    if w.tabs
        .action(Action::NewTab, &w.window, &mut w.scene, session, false)
        .is_err()
        || w.tabs.items.len() == count
    {
        platform::debug("Voyager7: the tab's copy could not be created\n");
        return;
    }
    let tab = w.tabs.items.remove(w.tabs.active);
    let at = at.min(w.tabs.items.len());
    w.tabs.items.insert(at, tab);
    w.tabs.active = at;
    w.tabs.capture = true;
    w.changed = true;
}

/// A tab Ctrl-dragged along its own strip: its copy goes in at `at`.
pub(super) fn copy_in_place(w: &mut LiveWindow, source: usize, at: usize, session: Session<'_>) {
    let cwd = w
        .tabs
        .items
        .get(source)
        .filter(|_| w.scene.settings.tab_inherit)
        .and_then(Tab::surface)
        .and_then(Surface::cwd);
    new_tab(w, at, cwd.as_deref(), session);
}
