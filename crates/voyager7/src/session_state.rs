//! `window-save-state`: the open windows as `v7_core::session` keeps them,
//! and the windows of a saved state opened again. Files are
//! `crate::session_files`'s.
use super::{FontSize, LiveWindow, Session, Surface, Tab, open_window, platform, tab_splits};
use alloc::{format, rc::Rc, string::String, vec::Vec};
use v7_core::session::{
    OUTPUT_BYTES_MAX, OUTPUT_TOTAL_MAX, SavedSurface, SavedTab, SavedWindow, Session as Saved,
    output_tail,
};
use v7_core::split_tree::SplitTree;
use v7_core::window_config::SaveState;

/// The output a saved terminal keeps: its primary screen and scrollback
/// as VT, the tail that fits `budget`. None on the alternate screen, where
/// a full-screen program's screen would come back without the program.
fn output(surface: &Surface, budget: usize) -> Option<Vec<u8>> {
    if surface.terminal.active_screen().ok()? != 0 {
        return None;
    }
    let text = surface
        .terminal
        .format(v7_vt::viewport::Content::Screen, v7_vt::viewport::Emit::Vt)
        .ok()??;
    let tail = output_tail(&text, budget.min(OUTPUT_BYTES_MAX));
    (!tail.is_empty()).then_some(tail)
}

/// The windows as saved state; with `outputs`, each terminal's output too.
pub(super) fn capture(
    windows: &[LiveWindow],
    with_outputs: bool,
) -> (Saved, Vec<(String, Vec<u8>)>) {
    let mut saved = Saved::default();
    let mut outputs: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total = 0_usize;
    // The quick terminal is not restored, as in Ghostty (ADR 0018).
    let kept = windows.iter().filter(|w| w.window.quick().is_none());
    for w in kept.take(v7_core::session::WINDOWS_MAX) {
        let Some(placement) = w.window.placement() else {
            continue;
        };
        let mut window = SavedWindow {
            rect: placement.rect,
            maximized: placement.maximized,
            active: w.tabs.active.min(w.tabs.items.len().saturating_sub(1)),
            tabs: Vec::new(),
        };
        for tab in w.tabs.items.iter().take(v7_core::session::TABS_MAX) {
            let (shape, leaves) = tab.tree.shape();
            let mut surfaces = Vec::with_capacity(leaves.len());
            for id in &leaves {
                let Some(surface) = tab.surfaces.iter().find(|s| s.id == *id) else {
                    continue;
                };
                let mut name = None;
                if with_outputs
                    && total < OUTPUT_TOTAL_MAX
                    && let Some(bytes) = output(surface, OUTPUT_TOTAL_MAX - total)
                {
                    let file = format!("{}.vt", outputs.len());
                    total += bytes.len();
                    name = Some(file.clone());
                    outputs.push((file, bytes));
                }
                surfaces.push(SavedSurface {
                    centipoints: font_centipoints(surface.font_size),
                    profile: surface.profile.clone(),
                    cwd: surface.cwd(),
                    title: surface.fixed_title.clone(),
                    output: name,
                });
            }
            if surfaces.len() != leaves.len() {
                continue;
            }
            let index = |id: u64| leaves.iter().position(|l| *l == id);
            window.tabs.push(SavedTab {
                shape,
                focused: index(tab.focused).unwrap_or(0),
                zoomed: tab.tree.zoomed().and_then(index),
                title: tab.title_override.clone(),
                surfaces,
            });
        }
        if !window.tabs.is_empty() {
            window.active = window.active.min(window.tabs.len() - 1);
            saved.windows.push(window);
        }
    }
    (saved, outputs)
}
fn font_centipoints(size: FontSize) -> u32 {
    let centipoints = size.points * 100.0 + 0.5;
    if centipoints.is_finite() && centipoints >= 0.0 {
        // In range: font sizes are capped far below u32.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = centipoints as u32;
        whole
    } else {
        0
    }
}

/// Save the windows now, as `window-save-state` asks, with their output
/// when `v7-window-save-scrollback` does.
pub(super) fn save(windows: &[LiveWindow], settings: &crate::settings::Settings) {
    if settings.window.save_state == SaveState::Never {
        crate::session_files::discard(&settings.class);
        return;
    }
    let (saved, outputs) = capture(windows, settings.window.save_scrollback);
    crate::session_files::write(&settings.class, &saved, &outputs);
}
/// Hand the layout to the session-end handler, which writes it if Windows
/// ends the session before the next full save.
pub(super) fn snapshot(windows: &[LiveWindow], settings: &crate::settings::Settings) {
    if settings.window.save_state == SaveState::Never {
        return;
    }
    let Some(path) = crate::session_files::state_path(&settings.class) else {
        return;
    };
    let (saved, _) = capture(windows, false);
    platform::session_end::snapshot(path, saved.serialize().into_bytes());
}
/// Voyager7 quits normally: `always` saves the windows still open; the
/// others keep nothing (Ghostty's `default` saves only when the system
/// ends the app, as Windows does when the session ends).
pub(super) fn quitting(windows: &[LiveWindow], settings: &crate::settings::Settings) {
    if platform::session_end::ending() {
        save(windows, settings);
        platform::session_end::saved();
    } else if settings.window.save_state == SaveState::Always {
        save(windows, settings);
    } else {
        crate::session_files::discard(&settings.class);
    }
}

/// How often the session-end layout is refreshed, at most.
const SNAPSHOT_MS: u64 = 3_000;
/// After each pass: save for a session end, and refresh the layout the
/// session-end handler keeps. Returns when the layout was last taken.
pub(super) fn pass(windows: &[LiveWindow], settings: &crate::settings::Settings, at: u64) -> u64 {
    if settings.window.save_state == SaveState::Never {
        return at;
    }
    if platform::session_end::ending() {
        save(windows, settings);
        platform::session_end::saved();
    }
    let now = platform::fonts::milliseconds();
    if now.saturating_sub(at) < SNAPSHOT_MS {
        return at;
    }
    snapshot(windows, settings);
    now
}
/// At start: a restart for a Windows update starts Voyager7 again (with
/// the same class and configuration), whose windows then come back.
pub(super) fn started(settings: &crate::settings::Settings) {
    if settings.window.save_state == SaveState::Never {
        return;
    }
    if let Some(directory) = crate::session_files::directory(&settings.class) {
        let root = platform::fonts::environment("LOCALAPPDATA");
        platform::fonts::create_directory(&format!("{root}\\Voyager7"));
        platform::fonts::create_directory(&format!("{root}\\Voyager7\\session"));
        platform::fonts::create_directory(&directory);
    }
    let arguments = platform::arguments();
    let mut kept: Vec<String> = Vec::new();
    let mut iter = arguments.iter().skip(1);
    while let Some(argument) = iter.next() {
        if argument.starts_with("--class=") || argument.starts_with("--config-file=") {
            kept.push(crate::instances::quote(argument));
        } else if argument == "--config"
            && let Some(path) = iter.next()
        {
            kept.push(String::from("--config"));
            kept.push(crate::instances::quote(path));
        }
    }
    platform::session_end::register_restart(&kept.join(" "));
}

/// The Session a saved terminal starts with: its profile (else the default
/// one) and its working directory when that folder still exists.
fn launch_for(
    settings: &crate::settings::Settings,
    saved: &SavedSurface,
) -> (crate::profiles::Launch, Option<String>) {
    let cwd = saved.cwd.clone().filter(|d| platform::is_folder(d));
    let options = crate::instances::Options {
        profile: saved.profile.clone(),
        cwd: cwd.clone(),
        ..crate::instances::Options::default()
    };
    let launch = crate::profiles::requested(settings, &options);
    // An elevated profile would open another (Administrator) Voyager7.
    if launch.elsewhere() {
        return (crate::profiles::Launch::default_for(settings), cwd);
    }
    (launch, cwd)
}
fn font(settings: &crate::settings::Settings, saved: &SavedSurface) -> FontSize {
    let mut size = FontSize::configured(settings.font.size);
    #[allow(clippy::cast_precision_loss)] // Centipoints of a font size.
    let points = saved.centipoints as f32 / 100.0;
    if saved.centipoints != 0 && (points - size.points).abs() > 0.001 {
        size = FontSize::configured(points);
        size.adjusted = true;
        size.original = settings.font.size;
    }
    size
}

/// The first terminal a saved state opens, which the first window starts
/// with: its launch options and output.
#[must_use]
pub fn first(saved: &Saved) -> Option<&SavedSurface> {
    saved.windows.first()?.tabs.first()?.surfaces.first()
}

/// Open the saved state's windows: the first one is `windows[0]`, whose
/// only terminal already started as the saved first terminal (`first`).
pub(super) fn apply(windows: &mut Vec<LiveWindow>, saved: &Saved, template: Session<'_>) {
    let Some(settings) = windows.first().map(|w| Rc::clone(&w.scene.settings)) else {
        return;
    };
    for (index, window) in saved.windows.iter().enumerate() {
        if index > 0 {
            let Some(first) = window.tabs.first().and_then(|t| t.surfaces.first()) else {
                continue;
            };
            let (launch, cwd) = launch_for(&settings, first);
            let output = crate::session_files::output(&settings.class, first.output.as_deref());
            let session = Session {
                cwd: cwd.as_deref(),
                ..launch.session(template)
            };
            let Ok(opened) = open_window(
                session,
                Some(Rc::clone(&settings)),
                Some(font(&settings, first)),
                output.as_deref(),
            ) else {
                platform::debug("Voyager7: a saved window could not be opened\n");
                continue;
            };
            windows.push(opened);
        }
        let Some(w) = windows.last_mut() else {
            return;
        };
        w.window.restore_placement(platform::placement::Placement {
            rect: window.rect,
            maximized: window.maximized,
        });
        restore_tabs(w, window, &settings, template);
    }
}
/// Rebuild a window's saved tabs around the terminal it opened with.
fn restore_tabs(
    w: &mut LiveWindow,
    saved: &SavedWindow,
    settings: &crate::settings::Settings,
    template: Session<'_>,
) {
    let Some(mut opened) = w.tabs.take(0) else {
        return;
    };
    let mut existing = opened.surfaces.pop();
    let size = tab_splits::layout_size(&w.window, &w.scene).unwrap_or((0, 0));
    for tab in &saved.tabs {
        let mut surfaces: Vec<Surface> = Vec::with_capacity(tab.surfaces.len());
        for (leaf, surface) in tab.surfaces.iter().enumerate() {
            if leaf == 0
                && let Some(started) = existing.take()
            {
                surfaces.push(started);
                continue;
            }
            let (launch, cwd) = launch_for(settings, surface);
            let output = crate::session_files::output(&settings.class, surface.output.as_deref());
            let session = Session {
                cwd: cwd.as_deref(),
                ..launch.session(template)
            };
            match Surface::restored(
                &w.window,
                &mut w.scene,
                session,
                font(settings, surface),
                size,
                output.as_deref(),
            ) {
                Ok(started) => surfaces.push(started),
                Err(()) => platform::debug("Voyager7: a saved terminal could not be started\n"),
            }
        }
        let ids: Vec<u64> = surfaces.iter().map(|s| s.id).collect();
        let tree = if ids.len() == tab.surfaces.len() {
            SplitTree::from_shape(&tab.shape, &ids)
        } else {
            None
        };
        let mut surfaces = surfaces.into_iter();
        let Some(first) = surfaces.next() else {
            continue;
        };
        let mut restored = Tab::new(first);
        if let Some(mut tree) = tree {
            restored.surfaces.extend(surfaces);
            tree.zoom(tab.zoomed.and_then(|z| ids.get(z).copied()));
            restored.focused = ids.get(tab.focused).copied().unwrap_or(restored.focused);
            restored.tree = tree;
        }
        restored.title_override.clone_from(&tab.title);
        w.tabs.items.push(restored);
    }
    if w.tabs.items.is_empty() {
        // Nothing could be rebuilt: keep the window's own terminal.
        if let Some(started) = existing {
            w.tabs.items.push(Tab::new(started));
        }
    }
    w.tabs.active = saved.active.min(w.tabs.items.len().saturating_sub(1));
    w.tabs.capture = true;
    w.changed = true;
}
