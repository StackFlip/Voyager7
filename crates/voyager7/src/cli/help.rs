//! Voyager7's own CLI help, written for Windows in scripts/voyager7-cli-help.txt
//! and stored zlib-compressed as data/action-docs.z by scripts/gen-ghostty-cli.py.
//! Each section starts with a `[action] summary` line; the summary feeds the
//! action list and the rest is that action's `--help` text.
// String and format! come from the parent, so xtask's tests can include this file.
use super::{String, format, inventory};
use core::fmt::Write;

/// Actions that work today. The others are recognized but pending (ADR 0010).
pub fn implemented(action: &str) -> bool {
    matches!(
        action,
        "version"
            | "help"
            | "list-fonts"
            | "list-keybinds"
            | "list-colors"
            | "list-themes"
            | "list-actions"
            | "ssh"
            | "ssh-cache"
            | "edit-config"
            | "show-config"
            | "explain-config"
            | "validate-config"
            | "show-face"
            | "crash-report"
            | "boo"
            | "new-window"
            | "new-tab"
            | "toggle-quick-terminal"
            | "show-licenses"
    )
}

/// The marker appended to pending actions in the top-level action list.
pub const PENDING: &str = " (not yet supported)";

/// The `(summary, body)` of an action's section in the help source.
pub fn section<'a>(docs: &'a str, action: &str) -> Option<(&'a str, &'a str)> {
    docs.strip_prefix('[')?.split("\n[").find_map(|chunk| {
        let (header, body) = chunk.split_once('\n').unwrap_or((chunk, ""));
        let (name, summary) = header.split_once("] ")?;
        (name == action).then_some((summary, body.trim_end_matches('\n')))
    })
}

/// The complete `--help` output for an inventory action.
pub fn render(action: &str, docs: &str) -> Option<String> {
    let (_, body) = section(docs, action)?;
    if action != "help" {
        return Some(if body.starts_with("Usage: ") {
            format!("{body}\n")
        } else {
            format!("Usage: voyager7 +{action} [options]\n\n{body}\n")
        });
    }
    let width = inventory::ACTIONS
        .iter()
        .map(|(name, _)| name.len())
        .max()
        .unwrap_or(0);
    let mut text =
        format!("Usage: voyager7 [+action] [options]\n\n{body}\n\nAvailable actions:\n\n");
    for (name, _) in inventory::ACTIONS {
        let (summary, _) = section(docs, name)?;
        let pending = if implemented(name) { "" } else { PENDING };
        writeln!(text, "  +{name:<width$}  {summary}{pending}").ok()?;
    }
    text.push_str("\nSpecify +<action> --help to see the help for a specific action.\n");
    Some(text)
}
