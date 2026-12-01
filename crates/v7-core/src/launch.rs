//! Launch arguments that describe the new surface.
//!
//! A second `voyager7` process does not open its own window: it hands its
//! surface options to the running instance over IPC. Only these options travel,
//! so every way to name the command must be in this list, or the running
//! instance silently starts the default shell instead.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};

/// Prefixes of `--key=value` options that travel with the surface.
const SURFACE_PREFIXES: [&str; 6] = [
    "--command=",
    "--working-directory=",
    "--title=",
    // Ghostty's per-surface override; the config key keeps its own meaning.
    "--shell-integration=",
    "--v7-profile=",
    // The default-terminal hook's console agent (ADR 0015).
    "--v7-agent=",
];

/// Surface options from a full argument list (program name first), ready for
/// `Options::parse`.
///
/// - `--command=`, `--working-directory=`, `--title=`, `--shell-integration=`
///   and `--v7-profile=` (ADR 0013) pass through.
/// - `--shell X`, Voyager7's older spelling, becomes `--command=X`.
/// - `-e` and every word after it pass through unchanged, as in Ghostty. A
///   later `--command=` or `-e` overrides `--shell`, because the last one wins.
#[must_use]
pub fn surface_arguments(arguments: &[String]) -> Vec<String> {
    let args = arguments.get(1..).unwrap_or_default();
    let split = args.iter().position(|a| a == "-e").unwrap_or(args.len());
    let (options, command) = args.split_at(split);
    let mut result = Vec::new();
    if let Some(shell) = options
        .iter()
        .position(|a| a == "--shell")
        .and_then(|i| options.get(i + 1))
    {
        result.push(format!("--command={shell}"));
    }
    result.extend(
        options
            .iter()
            .filter(|a| SURFACE_PREFIXES.iter().any(|p| a.starts_with(p)))
            .cloned(),
    );
    result.extend(command.iter().cloned());
    result
}

/// The variable that names the surface a program runs in, Ghostty's
/// `GHOSTTY_SURFACE_ID`: `voyager7 +new-tab` run there opens its tab in that
/// surface's window.
pub const SURFACE_ID_VARIABLE: &str = "VOYAGER7_SURFACE_ID";

/// A surface id as Ghostty writes it: `0x` and 16 hexadecimal digits.
#[must_use]
pub fn surface_id_text(id: u64) -> String {
    format!("0x{id:016x}")
}

/// A `--surface-id` value as Ghostty parses it (Zig's `parseUnsigned` with
/// base 0): decimal, or `0x`, `0o` or `0b` digits, with `_` between digits.
#[must_use]
pub fn parse_surface_id(text: &str) -> Option<u64> {
    let (digits, radix) = [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ]
    .iter()
    .find_map(|(prefix, radix)| text.strip_prefix(prefix).map(|d| (d, *radix)))
    .unwrap_or((text, 10));
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }
    let mut value: u64 = 0;
    for c in digits.chars().filter(|c| *c != '_') {
        value = value
            .checked_mul(radix)?
            .checked_add(u64::from(c.to_digit(u32::try_from(radix).ok()?)?))?;
    }
    Some(value)
}

/// The lines of the notice for a new tab or split whose program could not
/// start, or whose folder could not be entered: the program and folder it
/// was given, so the user can tell which one is wrong. `None` for the
/// configured default shell, or no folder.
#[must_use]
pub fn failure_lines(program: Option<&str>, folder: Option<&str>) -> String {
    let mut lines = String::new();
    if let Some(program) = program.filter(|p| !p.is_empty()) {
        lines.push_str("Program: ");
        lines.push_str(program);
    }
    if let Some(folder) = folder.filter(|f| !f.is_empty()) {
        if !lines.is_empty() {
            lines.push('\n');
        }
        lines.push_str("Folder: ");
        lines.push_str(folder);
    }
    lines
}

/// What Voyager7 says when its first window's program could not start, as
/// it exits: there is no window left to show the F1 notice in. A bad
/// `command`, `-e` or folder would otherwise end the process silently, with
/// no window to open Settings from.
#[must_use]
pub fn first_failure_text(program: Option<&str>, folder: Option<&str>) -> String {
    let lines = failure_lines(program, folder);
    format!(
        "Voyager7: the terminal's program could not be started.\n{lines}{}\
Check the command or folder given on the command line or in the config file.\n",
        if lines.is_empty() { "" } else { "\n" }
    )
}
