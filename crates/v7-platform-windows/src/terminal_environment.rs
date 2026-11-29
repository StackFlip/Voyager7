//! Terminal metadata for shells launched by the interactive application.

/// What Voyager7 tells its children about itself, as Ghostty does with its own name.
/// `COLORTERM` is the only common way to learn about 24-bit colour: terminfo has no
/// such capability for `xterm-256color`, and SSH forwards no `TERM` beyond its name.
/// Without it Claude Code and Codex fall back to 256 or 16 colours. The program name
/// is one no tool maps to a graphics protocol, so image tools still probe (XTVERSION).
const IDENTITY: [(&str, &str); 3] = [
    ("COLORTERM", "truecolor"),
    ("TERM_PROGRAM", "Voyager7"),
    ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
];

/// `WSLENV` names the Windows variables WSL carries into Linux; without these
/// a shell in WSL sees no `COLORTERM` and falls back to 256 colours.
const WSL_SHARED: [&str; 3] = ["COLORTERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"];

/// `WSLENV` with Voyager7's identity appended to the user's own entries, or
/// `None` when it already names them all. An entry is `NAME` or
/// `NAME/flags`; a name the user listed keeps their flags.
fn wsl_environment(existing: &str) -> Option<alloc::string::String> {
    let listed = |name: &str| {
        existing.split(':').any(|entry| {
            entry
                .split('/')
                .next()
                .is_some_and(|key| key.eq_ignore_ascii_case(name))
        })
    };
    let mut value = alloc::string::String::from(existing);
    for name in WSL_SHARED.into_iter().filter(|name| !listed(name)) {
        if !value.is_empty() && !value.ends_with(':') {
            value.push(':');
        }
        value.push_str(name);
    }
    (value != existing).then_some(value)
}

fn prepare<A, E>(term: &str, mut apply: A) -> Result<(), E>
where
    A: FnMut(&'static str, Option<&'static str>) -> Result<(), E>,
{
    // Recognized terminal brands can select a graphics adapter before probing.
    for name in [
        "KITTY_WINDOW_ID",
        "GHOSTTY_RESOURCES_DIR",
        "WT_SESSION",
        "KONSOLE_VERSION",
        "ITERM_SESSION_ID",
        "WEZTERM_EXECUTABLE",
        "WARP_HONOR_PS1",
        "VSCODE_INJECTION",
        "TABBY_CONFIG_DIRECTORY",
    ] {
        apply(name, None)?;
    }
    if matches!(
        term,
        "xterm-kitty" | "xterm-ghostty" | "foot" | "foot-extra" | "rio"
    ) {
        apply("TERM", Some("xterm-256color"))?;
    }
    for (name, value) in IDENTITY {
        apply(name, Some(value))?;
    }
    Ok(())
}

/// Replace the launching emulator's identity with Voyager7's before starting any Backend.
/// # Errors
/// Returns the Windows error if an environment update fails.
#[cfg(windows)]
pub fn initialize() -> Result<(), u32> {
    use alloc::vec::Vec;
    use core::ptr;
    use windows_sys::Win32::{
        Foundation::{ERROR_ENVVAR_NOT_FOUND, GetLastError},
        System::Environment::SetEnvironmentVariableW,
    };

    let term = crate::fonts::environment("TERM");
    let wsl = wsl_environment(&crate::fonts::environment("WSLENV"));
    let apply = |name: &str, value: Option<&str>| {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let value = value.map(|text| text.encode_utf16().chain([0]).collect::<Vec<_>>());
        let data = value.as_ref().map_or(ptr::null(), Vec::as_ptr);
        // SAFETY: Both strings are terminated. A null value deletes the variable.
        let result = unsafe { SetEnvironmentVariableW(name.as_ptr(), data) };
        if result != 0 {
            return Ok(());
        }
        // SAFETY: Immediately reads this thread's environment update error.
        let error = unsafe { GetLastError() };
        if data.is_null() && error == ERROR_ENVVAR_NOT_FOUND {
            return Ok(());
        }
        Err(error)
    };
    prepare(&term, apply)?;
    match wsl {
        Some(value) => apply("WSLENV", Some(&value)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{prepare, wsl_environment};

    #[test]
    fn wsl_gets_voyager7_identity_after_the_users_own_variables() {
        assert_eq!(
            wsl_environment("").as_deref(),
            Some("COLORTERM:TERM_PROGRAM:TERM_PROGRAM_VERSION")
        );
        assert_eq!(
            wsl_environment("USERPROFILE/p:GOPATH/l").as_deref(),
            Some("USERPROFILE/p:GOPATH/l:COLORTERM:TERM_PROGRAM:TERM_PROGRAM_VERSION")
        );
        // A trailing separator is not doubled.
        assert_eq!(
            wsl_environment("WT_SESSION:").as_deref(),
            Some("WT_SESSION:COLORTERM:TERM_PROGRAM:TERM_PROGRAM_VERSION")
        );
    }

    #[test]
    fn wsl_entries_the_user_already_listed_keep_their_flags() {
        assert_eq!(
            wsl_environment("TERM_PROGRAM/u:colorterm").as_deref(),
            Some("TERM_PROGRAM/u:colorterm:TERM_PROGRAM_VERSION")
        );
        assert_eq!(
            wsl_environment("COLORTERM:TERM_PROGRAM:TERM_PROGRAM_VERSION/w"),
            None
        );
    }
    use std::collections::BTreeMap;

    #[test]
    fn shells_see_voyager7_instead_of_the_outer_emulator() {
        let mut environment = BTreeMap::from([
            ("TERM", "xterm-ghostty"),
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", "1.0"),
            ("KITTY_WINDOW_ID", "42"),
            ("GHOSTTY_RESOURCES_DIR", "outer"),
            ("WT_SESSION", "outer"),
            ("COLORTERM", "24bit"),
            ("PROMPT", "$P$G"),
        ]);
        prepare("xterm-ghostty", |name, value| {
            if let Some(value) = value {
                environment.insert(name, value);
            } else {
                environment.remove(name);
            }
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            environment,
            BTreeMap::from([
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("TERM_PROGRAM", "Voyager7"),
                ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
                ("PROMPT", "$P$G"),
            ]),
        );
    }

    #[test]
    fn a_plain_windows_launch_gains_truecolor() {
        // Explorer and cmd set none of these; TUIs over SSH (SendEnv COLORTERM) need them.
        let mut environment = BTreeMap::from([("PATH", "C:\\Windows")]);
        prepare("", |name, value| {
            if let Some(value) = value {
                environment.insert(name, value);
            } else {
                environment.remove(name);
            }
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(environment.get("COLORTERM"), Some(&"truecolor"));
        assert_eq!(environment.get("TERM_PROGRAM"), Some(&"Voyager7"));
        // TERM stays unset: Windows ports pick their own defaults from it.
        assert_eq!(environment.get("TERM"), None);
    }
}
