//! Windows 10's built-in console host crashes on a height shrink during a
//! cooked read (ADR 0012). The pane it took down stays with its last screen
//! and a line saying so; the window shows a notice once.
use super::platform;
use v7_core::app_state::{self, CONSOLE_HOST_NOTICE};

/// Written into the pane whose console host crashed, below its last output;
/// the cursor goes, as nothing reads input there any more.
pub(super) const PANE_LINE: &[u8] =
    b"\r\n\x1b[0m[Console host crashed. Close this split or tab.]\r\n\x1b[?25l";
const HEADING: &str = "Console host crashed";
const DETAIL: &str = "Windows' built-in console host stopped on a known bug, fixed in \
    newer console hosts. The shell in this pane has ended.";
const HINT: &str = "The installer and the portable zip include a fixed console host. \
    Or put conpty.dll and OpenConsole.exe beside voyager7.exe and set v7-conpty = auto.";

/// Show the notice unless "Don't show again" hid it; whether it shows.
pub(super) fn notice(window: &mut platform::Window) -> bool {
    let state = super::state_path().and_then(|(_, path)| platform::read_file(&path).ok());
    if app_state::hidden(CONSOLE_HOST_NOTICE, state.as_deref()) {
        return false;
    }
    window.config_notice(Some(&platform::Notice {
        heading: HEADING,
        detail: DETAIL,
        lines: "",
        hint: HINT,
        open: false,
        hideable: true,
        severity: platform::Severity::Warning,
    }));
    true
}
