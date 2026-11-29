//! `+list-keybinds`, `+list-actions` and `+crash-report`.
use super::{config, flag, output};
use alloc::string::String;

pub(super) fn keybinds(args: &[String]) -> Result<(), String> {
    let config = config::load(args, flag(args, "default", false)?)?;
    let mut bindings = v7_core::bindings::Bindings::default();
    for (key, value) in config.entries {
        if key == "keybind" {
            bindings.set(&value);
        }
    }
    let mut text = String::new();
    for (trigger, action) in bindings.entries() {
        text.push_str("keybind = ");
        text.push_str(trigger);
        text.push('=');
        text.push_str(&bindings.action_label(action));
        text.push('\n');
    }
    output(&text)
}

/// The actions from the real action table (`v7_core::action_list`).
pub(super) fn actions(args: &[String]) -> Result<(), String> {
    let docs = flag(args, "docs", false)?;
    let source = if docs {
        config::unpack(include_bytes!("data/keybind-docs.z"))?
    } else {
        String::new()
    };
    output(&v7_core::action_list::text(docs, |name| {
        source
            .split('\0')
            .filter_map(|entry| entry.split_once('\n'))
            .find(|(key, _)| *key == name)
            .map(|(_, text)| text)
    }))
}

/// The end of `+list-actions --help`: Ghostty's actions it leaves out,
/// from the same table, so it cannot go stale either.
pub(super) fn missing_actions_help() -> String {
    let mut text = String::from(
        "\nGhostty keybind actions that Voyager7 does not implement yet, which the\n\
         list leaves out:\n\n ",
    );
    let mut column = 1;
    let missing = v7_core::action_list::missing();
    for (index, name) in missing.iter().enumerate() {
        let separator = if index + 1 < missing.len() { "," } else { "" };
        if column + 1 + name.len() + separator.len() > 76 {
            text.push_str("\n ");
            column = 1;
        }
        text.push(' ');
        text.push_str(name);
        text.push_str(separator);
        column += 1 + name.len() + separator.len();
    }
    text.push('\n');
    text
}

/// Ghostty's listing of the reports saved on this computer; never sent.
pub(super) fn crash_reports() -> Result<(), String> {
    let text = v7_core::crash_report::list(crate::platform::crash::reports());
    if !text.is_empty() {
        output(&text)
    } else if crate::platform::cli::stdout_is_console() {
        output(v7_core::crash_report::NONE)
    } else {
        Ok(())
    }
}
