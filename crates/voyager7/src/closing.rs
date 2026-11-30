//! `confirm-close-surface` (`v7_core::confirm_close`): a close that would
//! end a running program asks first, in the window it was asked from, as
//! Ghostty's GTK close confirmation does for a split, a tab, a window or
//! the whole application. The action waits in its window until the answer.
use super::{LiveWindow, Surface, Tabs, platform};
use alloc::{string::String, vec::Vec};
use v7_core::bindings::Action;
use v7_core::confirm_close::{Process, Target, busy_process, needs_confirm, running};
use v7_core::window_config::ConfirmClose;

/// What `action` would close, if it closes terminals.
pub(super) fn target(action: Action) -> Option<Target> {
    Some(match action {
        Action::CloseSurface => Target::Surface,
        Action::CloseTab
        | Action::CloseIndex(_)
        | Action::CloseOtherTabs
        | Action::CloseTabsRight => Target::Tab,
        Action::CloseWindow => Target::Window,
        Action::CloseAllWindows | Action::Quit => Target::App,
        _ => return None,
    })
}

/// The surfaces a tab or split action closes in `tabs`.
fn closed_by(tabs: &Tabs, action: Action) -> Vec<&Surface> {
    let tab_surfaces = |index: usize| {
        tabs.items
            .get(index)
            .map(|tab| tab.surfaces.iter().collect::<Vec<_>>())
            .unwrap_or_default()
    };
    match action {
        Action::CloseSurface => tabs
            .items
            .get(tabs.active)
            .and_then(super::Tab::surface)
            .into_iter()
            .collect(),
        Action::CloseTab => tab_surfaces(tabs.active),
        Action::CloseIndex(index) => tab_surfaces(usize::from(index)),
        Action::CloseOtherTabs | Action::CloseTabsRight => {
            v7_core::surface_actions::tabs_to_close(action, tabs.active, tabs.items.len())
                .into_iter()
                .flat_map(tab_surfaces)
                .collect()
        }
        _ => tabs.items.iter().flat_map(|t| t.surfaces.iter()).collect(),
    }
}

/// What runs in `surface` when closing it asks first (empty when that is
/// not known); None when it may close at once.
fn busy(
    surface: &Surface,
    setting: ConfirmClose,
    snapshot: &mut Option<Vec<(u32, u32, String)>>,
) -> Option<String> {
    let backend = surface.input.backend.as_ref();
    let exited = backend.is_none_or(|b| b.finished() || b.exit_code().is_some());
    needs_confirm(setting, exited, surface.terminal.at_prompt(), || {
        // A console handed over: Voyager7 did not start it and cannot tell.
        let Some((root, depth)) = backend.and_then(v7_backend_conpty::ConPty::process) else {
            return Some(None);
        };
        let list = snapshot.get_or_insert_with(platform::processes::snapshot);
        let processes: Vec<Process<'_>> = list
            .iter()
            .map(|(id, parent, name)| Process {
                id: *id,
                parent: *parent,
                name,
            })
            .collect();
        busy_process(&processes, root, depth).map(Some)
    })
}

/// The first named busy program and how many other surfaces are busy, or
/// None when none of `surfaces` asks.
fn busy_in<'a>(
    surfaces: impl Iterator<Item = &'a Surface>,
    setting: ConfirmClose,
) -> Option<(String, usize)> {
    let mut snapshot = None;
    let mut first: Option<String> = None;
    let mut count = 0_usize;
    for surface in surfaces {
        let Some(name) = busy(surface, setting, &mut snapshot) else {
            continue;
        };
        count += 1;
        if first.as_deref().is_none_or(str::is_empty) {
            first = Some(name);
        }
    }
    let first = first?;
    Some((first, count.saturating_sub(1)))
}

fn show(window: &platform::Window, target: Target, busy: &(String, usize)) {
    let detail = if busy.0.is_empty() {
        String::new()
    } else {
        running(&busy.0, busy.1)
    };
    window.confirm_close([target.heading(), target.body(), &detail]);
}

/// Before `action` runs in `w`: when it would end a running program, ask
/// and keep the action for the answer. True when it must wait.
pub(super) fn ask(w: &LiveWindow, action: Action) -> bool {
    let Some(target) = target(action) else {
        return false;
    };
    if target == Target::App {
        return false;
    }
    let setting = w.scene.settings.window.confirm_close;
    if setting == ConfirmClose::False {
        return false;
    }
    if w.window.confirming() {
        // One question at a time: bring it forward.
        show(&w.window, target, &(String::new(), 0));
        return true;
    }
    let Some(busy) = busy_in(closed_by(&w.tabs, action).into_iter(), setting) else {
        return false;
    };
    show(&w.window, target, &busy);
    w.pending_close.set(Some((
        action,
        w.tabs.items.get(w.tabs.active).map(|t| t.id),
    )));
    true
}

/// Quit or close every window: the same over all windows, asked from
/// window `index`. True when it must wait.
pub(super) fn ask_all(windows: &[LiveWindow], index: usize, action: Action) -> bool {
    let Some(w) = windows.get(index) else {
        return false;
    };
    let setting = w.scene.settings.window.confirm_close;
    if setting == ConfirmClose::False {
        return false;
    }
    if w.window.confirming() {
        show(&w.window, Target::App, &(String::new(), 0));
        return true;
    }
    let surfaces = windows
        .iter()
        .flat_map(|w| w.tabs.items.iter().flat_map(|t| t.surfaces.iter()));
    let Some(busy) = busy_in(surfaces, setting) else {
        return false;
    };
    show(&w.window, Target::App, &busy);
    w.pending_close.set(Some((action, None)));
    true
}

/// The action an answered confirmation lets go ahead in `w`, once: None
/// after Cancel, or when its tab is no longer the active one.
pub(super) fn answered(w: &LiveWindow) -> Option<Action> {
    let close = w.window.close_answer()?;
    let (action, tab) = w.pending_close.take()?;
    if !close {
        return None;
    }
    if tab.is_some() && tab != w.tabs.items.get(w.tabs.active).map(|t| t.id) {
        return None;
    }
    Some(action)
}
