//! Where saved window state lives (`window-save-state`, `v7_core::session`):
//! `%LOCALAPPDATA%\Voyager7\session\CLASS\state`, with each terminal's saved
//! output beside it as `N.vt`. The folder is per `class`, as separate
//! instances keep separate windows. A state is read once and then deleted,
//! with its output files.
use crate::platform;
use alloc::{format, string::String, vec::Vec};
use v7_core::session::Session;

/// The class as one path component: letters, digits, `.`, `-` and `_`.
fn component(class: &str) -> String {
    let name: String = class
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() || name.chars().all(|c| c == '.') {
        String::from("_")
    } else {
        name
    }
}
/// The state folder for `class`; None without a local profile folder.
#[must_use]
pub fn directory(class: &str) -> Option<String> {
    let root = platform::fonts::environment("LOCALAPPDATA");
    if root.is_empty() {
        return None;
    }
    Some(format!("{root}\\Voyager7\\session\\{}", component(class)))
}
fn state_file(directory: &str) -> String {
    format!("{directory}\\state")
}
/// Delete the state and the output files it names.
pub fn discard(class: &str) {
    let Some(directory) = directory(class) else {
        return;
    };
    let path = state_file(&directory);
    if let Some(session) = platform::read_file(&path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| Session::parse(&text))
    {
        delete_outputs(&directory, &session);
    }
    if platform::delete_file(&path).is_err() {
        platform::debug("Voyager7: the saved window state could not be deleted\n");
    }
}
fn delete_outputs(directory: &str, session: &Session) {
    for window in &session.windows {
        for tab in &window.tabs {
            for surface in &tab.surfaces {
                if let Some(name) = &surface.output {
                    // A failure only leaves a file the next save overwrites.
                    let _ = platform::delete_file(&format!("{directory}\\{name}"));
                }
            }
        }
    }
}
/// Take the saved state of `class`: parsed, with the state file deleted
/// (its output files stay until `output` reads them). A state that does not
/// parse is deleted and ignored.
#[must_use]
pub fn take(class: &str) -> Option<Session> {
    let directory = directory(class)?;
    let path = state_file(&directory);
    let bytes = platform::read_file(&path).ok()?;
    let session = String::from_utf8(bytes)
        .ok()
        .and_then(|text| Session::parse(&text));
    if platform::delete_file(&path).is_err() {
        platform::debug("Voyager7: the saved window state could not be deleted\n");
    }
    session.filter(|s| !s.windows.is_empty())
}
/// A saved terminal's output, read once: the file is deleted.
#[must_use]
pub fn output(class: &str, name: Option<&str>) -> Option<Vec<u8>> {
    let name = name.filter(|n| v7_core::session::output_name(n))?;
    let path = format!("{}\\{name}", directory(class)?);
    let bytes = platform::read_file(&path).ok();
    let _ = platform::delete_file(&path);
    bytes.filter(|b| b.len() <= v7_core::session::OUTPUT_BYTES_MAX)
}
/// Replace the saved state of `class` with `session` and `outputs`
/// (file name, bytes); an empty session deletes it.
pub fn write(class: &str, session: &Session, outputs: &[(String, Vec<u8>)]) {
    let Some(directory) = directory(class) else {
        return;
    };
    discard(class);
    if session.windows.is_empty() {
        return;
    }
    let root = platform::fonts::environment("LOCALAPPDATA");
    platform::fonts::create_directory(&format!("{root}\\Voyager7"));
    platform::fonts::create_directory(&format!("{root}\\Voyager7\\session"));
    platform::fonts::create_directory(&directory);
    for (name, bytes) in outputs {
        if platform::write_file(&format!("{directory}\\{name}"), bytes).is_err() {
            platform::debug("Voyager7: a terminal's output could not be saved\n");
        }
    }
    if platform::write_file(&state_file(&directory), session.serialize().as_bytes()).is_err() {
        platform::debug("Voyager7: the window state could not be saved\n");
    }
}
/// The state file's path, for the session-end snapshot.
#[must_use]
pub fn state_path(class: &str) -> Option<String> {
    directory(class).map(|d| state_file(&d))
}

/// Show a terminal's saved output in a new terminal, before its program
/// starts: the lines go up into the scrollback, so the program's first
/// screen (which may clear it) starts on an empty screen below them.
pub fn show_output(terminal: &mut v7_vt::Terminal, output: &[u8]) {
    terminal.write(output);
    terminal.write(b"\x1b[0m\r\n");
    let rows = terminal.size().map_or(24, |(_, rows)| rows);
    for _ in 0..rows {
        terminal.write(b"\n");
    }
    terminal.write(b"\x1b[H");
}
