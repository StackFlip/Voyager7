//! Windows' "default terminal application" entry points (ADR 0014).
use crate::platform;
use alloc::{format, string::String};
use v7_core::default_terminal::Choice;

/// COM started this process (`-Embedding`) to receive one console.
pub fn embedding(arguments: &[String]) -> Option<Result<platform::defterm::Received, u32>> {
    if !arguments
        .iter()
        .skip(1)
        .any(|a| a.eq_ignore_ascii_case("-Embedding") || a.eq_ignore_ascii_case("/Embedding"))
    {
        return None;
    }
    Some(platform::defterm::serve(60_000).inspect_err(|error| {
        platform::debug(&format!(
            "Voyager7: no default-terminal handoff arrived (error {error})\n"
        ));
    }))
}

/// The arguments COM gives a Voyager7 started for a handoff: this process's
/// own `--config` and `--class`, so a test copy never joins another instance.
fn server_arguments(arguments: &[String]) -> String {
    let mut words = alloc::vec::Vec::new();
    let mut iter = arguments.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--config"
            && let Some(path) = iter.next()
        {
            words.push(crate::instances::quote("--config"));
            words.push(crate::instances::quote(path));
        } else if arg.starts_with("--class=") {
            words.push(crate::instances::quote(arg));
        }
    }
    words.join(" ")
}

/// `--diag-default-terminal=show|windows|conhost|voyager7|windows-terminal`:
/// report or set the per-user choice, as the Settings window does;
/// `uninstall` runs the uninstaller's restore for this directory.
pub fn diagnostic(arguments: &[String]) -> Option<u32> {
    let value = arguments
        .iter()
        .find_map(|a| a.strip_prefix("--diag-default-terminal="))?;
    platform::cli::attach();
    let result = if value == "show" {
        Ok(())
    } else if value == "uninstall" {
        // What the uninstaller does for this executable's directory.
        platform::ipc::executable_path()
            .map(|exe| {
                platform::defterm::uninstall(exe.rsplit_once('\\').map_or("", |(d, _)| d));
            })
            .map_err(|e| format!("executable: {e}"))
    } else {
        Choice::parse(value)
            .ok_or_else(|| format!("unknown choice {value}"))
            .and_then(|choice| {
                apply(
                    choice,
                    &server_arguments(arguments),
                    arguments.iter().any(|a| a == "--diag-defterm-local"),
                )
            })
    };
    let (entries, current) = platform::defterm::entries();
    let mut text = format!(
        "supported={} windows-terminal={} current={} name={}\n",
        platform::defterm::supported(),
        platform::defterm::windows_terminal(),
        platform::defterm::current().key(),
        entries.get(current).map_or("", |(_, name)| name.as_str())
    );
    if let Err(message) = &result {
        text.push_str("error: ");
        text.push_str(message);
        text.push('\n');
    }
    let _ = platform::cli::output(&text, result.is_err());
    Some(u32::from(result.is_err()))
}

/// Make `choice` the default terminal, registering this executable's directory.
/// # Errors
/// Returns why it could not be set.
pub fn apply(choice: Choice, arguments: &str, local: bool) -> Result<(), String> {
    let exe = platform::ipc::executable_path().map_err(|e| format!("executable: {e}"))?;
    let directory = exe.rsplit_once('\\').map_or("", |(d, _)| d);
    platform::defterm::set(choice, directory, arguments, local)
}
