//! Voyager7's console window stays hidden: a client may hide it, never show it.
//!
//! The agent's console is created hidden, and only its contents reach the tab. A
//! console client that shows its own console window (`ShowWindow(GetConsoleWindow(),
//! …)`) would put a bare conhost window, mirroring the tab, on the desktop and
//! activate it. Win32-OpenSSH's ssh.exe does exactly that on Win7, where it tracks
//! the console's window rectangle around every write, and the agent moves that
//! rectangle on each Voyager7 resize.

/// `SW_HIDE`, the one `ShowWindow` command that keeps a window hidden.
const SW_HIDE: i32 = 0;
/// `SWP_SHOWWINDOW`.
const SWP_SHOWWINDOW: u32 = 0x0040;

/// Whether a client's `ShowWindow(window, command)` may reach the window, where
/// `hosted` is the console window the process started in (0 when it had none).
#[must_use]
pub const fn passes(window: usize, hosted: usize, command: i32) -> bool {
    window == 0 || window != hosted || command == SW_HIDE
}

/// A client's `SetWindowPos` flags for `window`, without `SWP_SHOWWINDOW` when
/// `window` is the hosted console window.
#[must_use]
pub const fn position_flags(window: usize, hosted: usize, flags: u32) -> u32 {
    if window != 0 && window == hosted {
        flags & !SWP_SHOWWINDOW
    } else {
        flags
    }
}
