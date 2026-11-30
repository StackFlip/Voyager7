//! Tabs dragged between windows. A tab torn out of a strip, a window's only
//! tab, or a one-tab window dragged by its title bar onto another window's
//! tabs rides in a window that follows the pointer (`platform::Carry`).
//! While it hovers a window's strip or caption, that strip opens the slot
//! and shows itself if hidden, and the carrier steps off screen so the slot
//! is visible (Chrome hides its dragged window the same way). Released there,
//! the tab joins that window. A title-bar drag that leaves every strip goes
//! back to the system move loop (Aero Snap, drag to maximize).
//!
//! Ctrl makes it a copy, live: the original stays where it was (a torn tab
//! goes home and the drag goes on from its strip), the pointer shows the
//! drag-copy cursor, and where it is let go a new tab starts like `new_tab`,
//! in the source tab's working directory when `tab-inherit-working-directory`
//! (a new window: `window-…`) allows. Ctrl up again tears the tab off.
use super::{
    FontSize, LiveWindow, Session, String, Surface, Tab, Vec, open_window, platform, rehome,
};
use v7_core::bindings::Action;

/// A top-level window, as `platform::Window::handle` gives it.
pub(super) type Handle = *mut core::ffi::c_void;

#[derive(Clone, Copy, Debug)]
pub(super) enum Drag {
    /// A window following the pointer with a tab, its client point `grab`
    /// under it: torn out of `home` (the old window and index), else a
    /// window's only tab; `caption` when its title bar started the drag.
    Carry {
        window: Handle,
        grab: (i32, i32),
        home: Option<(Handle, usize)>,
        caption: bool,
    },
    /// Ctrl outside a strip: tab `index` of `window` stays put; the copy is
    /// made where the pointer lets go.
    Copy {
        window: Handle,
        index: usize,
        grab: (i32, i32),
    },
}

fn find(windows: &mut [LiveWindow], handle: Handle) -> Option<&mut LiveWindow> {
    windows.iter_mut().find(|w| w.window.handle() == handle)
}

/// Follow the drag's latest event; the drag as it goes on, None once over.
pub(super) fn follow(
    windows: &mut Vec<LiveWindow>,
    drag: Drag,
    session: Session<'_>,
) -> Option<Drag> {
    let window = match drag {
        Drag::Carry { window, .. } | Drag::Copy { window, .. } => window,
    };
    let Some(event) = find(windows, window).map(|w| w.window.take_carry()) else {
        hover(windows, window, None, None);
        return None;
    };
    let Some(event) = event else {
        return Some(drag);
    };
    match drag {
        Drag::Carry { .. } => carried(windows, event, drag, session),
        Drag::Copy { index, grab, .. } => {
            copied(windows, event, (window, index, grab), session);
            matches!(event, platform::Carry::Move { .. }).then_some(drag)
        }
    }
}

/// An event of a carried window.
fn carried(
    windows: &mut Vec<LiveWindow>,
    event: platform::Carry,
    drag: Drag,
    session: Session<'_>,
) -> Option<Drag> {
    let Drag::Carry {
        window,
        grab,
        home,
        caption,
    } = drag
    else {
        return None;
    };
    match event {
        platform::Carry::Move { x, y, copy } => {
            if copy && let Some(resumed) = to_copy(windows, window, grab, home, session) {
                return Some(resumed);
            }
            let below = find(windows, window).map(|w| w.window.window_below(x, y));
            // Over a strip the carrier steps aside so the opened slot shows.
            let over = hover(windows, window, below, Some((x, y))).is_some();
            let w = find(windows, window)?;
            w.window.carry_park(over);
            if over || !caption {
                return Some(drag);
            }
            // Off every strip a title-bar drag is a window move again.
            w.window.system_move(grab);
            let grab = w.window.take_caption_drag()?;
            w.window.carry(grab);
            Some(Drag::Carry {
                window,
                grab,
                home,
                caption,
            })
        }
        platform::Carry::Drop { x, y, copy } => {
            let below = find(windows, window).map(|w| w.window.window_below(x, y));
            let target = hover(windows, window, below, Some((x, y)));
            hover(windows, window, None, None);
            drop(
                windows,
                (window, grab, home),
                target,
                copy.then_some((x, y)),
                session,
            );
            None
        }
        platform::Carry::Cancel => {
            hover(windows, window, None, None);
            // The platform put a carried window back; a torn tab goes home.
            if let Some((home, index)) = home {
                let to = windows.iter().position(|w| w.window.handle() == home);
                move_tab(windows, window, to.map(|to| (to, index)), session);
            }
            None
        }
    }
}

/// Ctrl went down while carrying: the original goes back (a torn tab home,
/// a window to where it was) and the drag goes on as a copy from its strip.
/// None when that strip can't take it (a window without one keeps carrying;
/// its drop still copies).
fn to_copy(
    windows: &mut [LiveWindow],
    window: Handle,
    grab: (i32, i32),
    home: Option<(Handle, usize)>,
    session: Session<'_>,
) -> Option<Drag> {
    let (strip, index) = home.unwrap_or((window, 0));
    if home.is_none() {
        let w = find(windows, window).filter(|w| w.window.strip_shown())?;
        w.window.carry_stop();
        w.window.carry_back();
    } else {
        let to = windows.iter().position(|w| w.window.handle() == strip);
        hover(windows, window, None, None);
        move_tab(windows, window, to.map(|to| (to, index)), session);
    }
    let w = find(windows, strip)?;
    w.present(session).ok()?;
    w.window.resume_copy(index).then_some(Drag::Copy {
        window: strip,
        index,
        grab,
    })
}

/// An event of a copy drag from a strip.
fn copied(
    windows: &mut Vec<LiveWindow>,
    event: platform::Carry,
    (window, index, grab): (Handle, usize, (i32, i32)),
    session: Session<'_>,
) {
    match event {
        platform::Carry::Move { x, y, .. } => {
            let below = platform::window_through(core::ptr::null_mut(), x, y);
            hover(windows, window, Some(below), Some((x, y)));
        }
        platform::Carry::Drop { x, y, .. } => {
            let below = platform::window_through(core::ptr::null_mut(), x, y);
            let target = hover(windows, window, Some(below), Some((x, y)));
            hover(windows, window, None, None);
            let Some(source) = windows.iter().position(|w| w.window.handle() == window) else {
                return;
            };
            let Some(settings) = windows.get(source).map(|w| w.scene.settings.clone()) else {
                return;
            };
            let surface = |windows: &[LiveWindow], inherit: bool| {
                windows
                    .get(source)
                    .filter(|_| inherit)
                    .and_then(|w| w.tabs.items.get(index))
                    .and_then(Tab::surface)
                    .and_then(Surface::cwd)
            };
            if let Some((to, slot)) = target {
                let cwd = surface(windows, settings.tab_inherit);
                if let Some(w) = windows.get_mut(to) {
                    new_tab(w, slot, cwd.as_deref(), session);
                    w.window.activate();
                }
            } else {
                let cwd = surface(windows, settings.window_inherit);
                copy_window(windows, (x - grab.0, y - grab.1), cwd.as_deref(), session);
            }
        }
        platform::Carry::Cancel => {
            hover(windows, window, None, None);
        }
    }
}

/// Tell every window but `dragged` whether the tab hovers it at `point`, the
/// top-level window `below` it; the window there and its slot, if any.
fn hover(
    windows: &mut [LiveWindow],
    dragged: Handle,
    below: Option<Handle>,
    point: Option<(i32, i32)>,
) -> Option<(usize, usize)> {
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

/// A new window at client origin `at` with a copy of the tab, started like
/// `new_tab` in `cwd`.
fn copy_window(
    windows: &mut Vec<LiveWindow>,
    at: (i32, i32),
    cwd: Option<&str>,
    session: Session<'_>,
) {
    let Some(settings) = windows.first().map(|w| w.scene.settings.clone()) else {
        return;
    };
    let font = FontSize::inherit(None, settings.font_inherit, settings.font.size);
    platform::place_next_window(at.0, at.1);
    match open_window(
        Session {
            cwd: cwd.or(session.cwd),
            ..session
        },
        Some(settings),
        Some(font),
        None,
    ) {
        Ok(window) => windows.push(window),
        Err(()) => platform::debug("Voyager7: the tab's copy could not open a window\n"),
    }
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
    drag: (Handle, (i32, i32), Option<(Handle, usize)>),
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
        copy_window(windows, (x - grab.0, y - grab.1), cwd.as_deref(), session);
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
