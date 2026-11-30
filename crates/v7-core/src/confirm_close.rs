//! Ghostty's `confirm-close-surface` decision (`Surface.needsConfirmQuit`)
//! and the dialog text of its GTK `CloseConfirmationDialog`.
//!
//! Ghostty asks unless the terminal's program has exited or shell
//! integration puts the cursor at a prompt; `always` asks every time.
//! Where no OSC 133 step has arrived (a shell without integration, or
//! Windows 7's console, where cmd marks only some steps), Voyager7 looks at
//! the process tree instead: the terminal is busy when the program it
//! started is not a shell, or when its shell has a child process that is
//! not a console host.
extern crate alloc;
use crate::window_config::ConfirmClose;
use alloc::string::String;

/// Program file names that are shells waiting at a prompt when they have
/// no child process. Matched without case.
pub const SHELLS: [&str; 12] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "bash.exe",
    "sh.exe",
    "zsh.exe",
    "fish.exe",
    "nu.exe",
    "elvish.exe",
    "xonsh.exe",
    "tcc.exe",
    "4nt.exe",
];
/// Console hosts that sit under a shell without being a program it runs.
pub const HOSTS: [&str; 2] = ["conhost.exe", "openconsole.exe"];
/// Processes a walk looks at, at most (a process snapshot's own bound).
pub const PROCESSES_MAX: usize = 8192;

fn named(list: &[&str], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// One process of a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process<'a> {
    pub id: u32,
    pub parent: u32,
    pub name: &'a str,
}

/// What keeps a terminal busy in the process tree under `root`, the
/// process its console started, whose shell is `depth` levels down (0 is
/// `root` itself): the program that is not a shell, or the shell's first
/// child that is not a console host. None when the shell waits idle or
/// is gone.
/// # Panics
/// Never: each process joins the walk at most once.
#[must_use]
pub fn busy_process(processes: &[Process<'_>], root: u32, depth: u32) -> Option<String> {
    let processes = processes.get(..processes.len().min(PROCESSES_MAX))?;
    let mut shell = processes.iter().find(|p| p.id == root)?;
    for _ in 0..depth.min(4) {
        shell = processes
            .iter()
            .find(|p| p.parent == shell.id && p.id != shell.id && !named(&HOSTS, p.name))?;
    }
    if !named(&SHELLS, shell.name) {
        return Some(shell.name.into());
    }
    // Breadth first through the shell's descendants, each at most once.
    let mut queue = alloc::vec![shell.id];
    let mut next = 0;
    while let Some(&parent) = queue.get(next) {
        next += 1;
        assert!(next <= processes.len() + 1);
        for p in processes {
            if p.parent != parent || p.id == parent || queue.contains(&p.id) {
                continue;
            }
            if !named(&HOSTS, p.name) {
                return Some(p.name.into());
            }
            queue.push(p.id);
        }
    }
    None
}

/// Whether closing a terminal asks first, and what runs in it if known
/// (empty when not). `at_prompt` is shell integration's answer
/// (`Terminal::at_prompt`), `busy` the process tree's (None for idle,
/// `Some(None)` when Voyager7 did not start the program and cannot tell).
pub fn needs_confirm(
    setting: ConfirmClose,
    exited: bool,
    at_prompt: Option<bool>,
    busy: impl FnOnce() -> Option<Option<String>>,
) -> Option<String> {
    if exited {
        return None;
    }
    match setting {
        ConfirmClose::False => None,
        ConfirmClose::Always => Some(busy().flatten().unwrap_or_default()),
        ConfirmClose::True => match at_prompt {
            Some(true) => None,
            Some(false) => Some(busy().flatten().unwrap_or_default()),
            None => busy().map(Option::unwrap_or_default),
        },
    }
}

/// What a close asks about: Ghostty's `CloseConfirmationDialog.Target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    App,
    Window,
    Tab,
    Surface,
}
impl Target {
    /// The heading (GTK's title), with Voyager7 for Ghostty.
    #[must_use]
    pub const fn heading(self) -> &'static str {
        match self {
            Self::App => "Quit Voyager7?",
            Self::Window => "Close Window?",
            Self::Tab => "Close Tab?",
            Self::Surface => "Close Split?",
        }
    }
    /// The explanation (GTK's body).
    #[must_use]
    pub const fn body(self) -> &'static str {
        match self {
            Self::App => "All terminal sessions will be terminated.",
            Self::Window => "All terminal sessions in this window will be terminated.",
            Self::Tab => "All terminal sessions in this tab will be terminated.",
            Self::Surface => "The currently running process in this split will be terminated.",
        }
    }
}
/// The line naming what runs, when the process tree knows: "Running:
/// ping.exe" or "Running: ping.exe and 2 more".
#[must_use]
pub fn running(first: &str, more: usize) -> String {
    if first.is_empty() {
        return String::new();
    }
    match more {
        0 => alloc::format!("Running: {first}"),
        n => alloc::format!("Running: {first} and {n} more"),
    }
}
