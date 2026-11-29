//! Launch arguments that describe the new surface.
//!
//! A second `voyager7` process does not open its own window: it hands its
//! surface options to the running instance over IPC. Only these options travel,
//! so every way to name the command must be in this list, or the running
//! instance silently starts the default shell instead.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};

/// Prefixes of `--key=value` options that travel with the surface.
const SURFACE_PREFIXES: [&str; 5] = [
    "--command=",
    "--working-directory=",
    "--title=",
    "--v7-profile=",
    // The default-terminal hook's console agent (ADR 0015).
    "--v7-agent=",
];

/// Surface options from a full argument list (program name first), ready for
/// `Options::parse`.
///
/// - `--command=`, `--working-directory=`, `--title=` and `--v7-profile=`
///   (ADR 0013) pass through.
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
