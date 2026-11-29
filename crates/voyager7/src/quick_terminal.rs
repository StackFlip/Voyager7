//! The quick terminal and `global:` keybinds in the application loop
//! (ADR 0018). The window is a `LiveWindow` like any other; this finds it,
//! opens it when there is none, and turns hotkeys into actions.
use super::{LiveWindow, Session, String, Vec, open_window, platform};
use v7_core::bindings::Action;

/// The `global:` hotkeys and the warnings not shown yet.
pub(super) struct Global {
    hotkeys: platform::quick::Hotkeys,
    /// Keys another program holds, said once in a toast.
    warnings: Vec<String>,
}
impl Global {
    pub(super) fn new(settings: &crate::settings::Settings) -> Self {
        let mut global = Self {
            hotkeys: platform::quick::Hotkeys::default(),
            warnings: Vec::new(),
        };
        global.register(settings);
        global
    }
    /// Register the configuration's `global:` keybinds again (startup and
    /// every reload).
    pub(super) fn register(&mut self, settings: &crate::settings::Settings) {
        for warning in self.hotkeys.register(&settings.bindings) {
            platform::debug(&alloc::format!("Voyager7: {warning}\n"));
            self.warnings.push(warning);
        }
    }
    /// The action of a `WM_HOTKEY` message.
    pub(super) fn action(&self, message: &platform::Message) -> Option<Action> {
        self.hotkeys.action(message)
    }
    /// Show pending warnings in the first shown window, once.
    pub(super) fn warn(&mut self, windows: &[LiveWindow]) {
        if self.warnings.is_empty() {
            return;
        }
        let Some(w) = windows
            .iter()
            .find(|w| w.window.quick().is_none_or(|q| q.visible()))
        else {
            return;
        };
        let text = self.warnings.join("\n");
        self.warnings.clear();
        w.window.toast(&text);
    }
}

/// Whether `w` is a hidden quick terminal: not a window to go to.
pub(super) fn hidden(w: &LiveWindow) -> bool {
    w.window.quick().is_some_and(|q| !q.visible())
}

/// `toggle_quick_terminal`: hide or show the quick terminal, opening one
/// (hidden, then sliding in) when there is none.
pub(super) fn toggle(
    windows: &mut Vec<LiveWindow>,
    session: Session<'_>,
    settings: &alloc::rc::Rc<crate::settings::Settings>,
) {
    let config = settings.quick_terminal;
    if let Some(w) = windows.iter().find(|w| w.window.quick().is_some()) {
        if let Some(quick) = w.window.quick() {
            if quick.visible() && w.window.is_fullscreen() {
                // Hiding leaves fullscreen first, as on macOS.
                if w.window.toggle_fullscreen().is_err() {
                    platform::debug("Voyager7: the quick terminal stayed fullscreen\n");
                }
            }
            quick.toggle(&config);
        }
        return;
    }
    platform::quick::open_next();
    let opened = open_window(session, Some(settings.clone()), None, None);
    // A failure before the window existed must not make the next one quick.
    platform::quick::take_next();
    match opened {
        Ok(w) => {
            if let Some(quick) = w.window.quick() {
                quick.show(&config);
            }
            windows.push(w);
        }
        Err(()) => platform::debug("Voyager7: the quick terminal could not be opened\n"),
    }
}

/// A reloaded configuration reaches the quick terminal (its place and size).
pub(super) fn configure(windows: &[LiveWindow], settings: &crate::settings::Settings) {
    for w in windows {
        if let Some(quick) = w.window.quick() {
            quick.configure(&settings.quick_terminal);
        }
    }
}

/// The window a `global:` key's window action goes to: the focused one.
pub(super) fn focused(windows: &[LiveWindow]) -> Option<usize> {
    windows.iter().position(|w| w.window.focused())
}
