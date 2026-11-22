//! A client in Voyager7's console may hide the console window but never show it.
//!
//! Win32-OpenSSH 10.4 ssh.exe (`processBuffer` in tnnet.c, Win7 path without
//! `ConPTY`) calls `ShowWindow(GetConsoleWindow(), SW_RESTORE)` before a write
//! whenever the console's window rectangle moved since its previous write, which
//! the agent does on every Voyager7 resize. Win32 constants are from WinUser.h.
use v7_hook::console_window::{passes, position_flags};

const HOSTED: usize = 0x0003_02a4;
const OTHER: usize = 0x0001_0010;
const SW_HIDE: i32 = 0;
const SW_SHOWNORMAL: i32 = 1;
const SW_SHOWMAXIMIZED: i32 = 3;
const SW_RESTORE: i32 = 9;
const SW_FORCEMINIMIZE: i32 = 11;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_HIDEWINDOW: u32 = 0x0080;

#[test]
fn every_show_command_on_the_hosted_console_window_is_swallowed() {
    // ssh.exe's two commands first, then the rest of WinUser.h's SW_ values.
    for command in [SW_RESTORE, SW_SHOWMAXIMIZED, SW_SHOWNORMAL]
        .into_iter()
        .chain(1..=SW_FORCEMINIMIZE)
    {
        assert!(!passes(HOSTED, HOSTED, command), "SW_ {command}");
    }
}

#[test]
fn hiding_the_hosted_console_window_still_reaches_it() {
    assert!(passes(HOSTED, HOSTED, SW_HIDE));
}

#[test]
fn other_windows_and_an_unknown_console_are_left_alone() {
    // A console the client allocated for itself, or any of its own windows.
    assert!(passes(OTHER, HOSTED, SW_RESTORE));
    // No console when the hook started (a GUI child such as notepad).
    assert!(passes(OTHER, 0, SW_SHOWNORMAL));
    // A null window is the caller's error to receive from the real API.
    assert!(passes(0, 0, SW_SHOWNORMAL));
    assert!(passes(0, HOSTED, SW_SHOWNORMAL));
}

#[test]
fn set_window_pos_cannot_show_the_hosted_console_window() {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
    assert_eq!(
        position_flags(HOSTED, HOSTED, flags),
        SWP_NOMOVE | SWP_NOSIZE
    );
    assert_eq!(
        position_flags(HOSTED, HOSTED, SWP_NOZORDER | SWP_HIDEWINDOW),
        SWP_NOZORDER | SWP_HIDEWINDOW
    );
    assert_eq!(position_flags(OTHER, HOSTED, flags), flags);
    assert_eq!(position_flags(OTHER, 0, flags), flags);
}
