//! Terminal metadata for shells launched by the interactive application.

fn prepare<A, E>(term: &str, mut apply: A) -> Result<(), E>
where
    A: FnMut(&'static str, Option<&'static str>) -> Result<(), E>,
{
    // Recognized terminal brands can select a graphics adapter before probing.
    for name in [
        "TERM_PROGRAM",
        "TERM_PROGRAM_VERSION",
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
    Ok(())
}

/// Reset the launching emulator's graphics hints before starting any Backend.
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
    prepare(&term, |name, value| {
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
    })
}

#[cfg(test)]
mod tests {
    use super::prepare;
    use std::collections::BTreeMap;

    #[test]
    fn shells_inherit_color_without_the_outer_emulators_graphics_identity() {
        let mut environment = BTreeMap::from([
            ("TERM", "xterm-ghostty"),
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", "1.0"),
            ("KITTY_WINDOW_ID", "42"),
            ("GHOSTTY_RESOURCES_DIR", "outer"),
            ("WT_SESSION", "outer"),
            ("COLORTERM", "truecolor"),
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
                ("PROMPT", "$P$G"),
            ]),
        );
    }
}
