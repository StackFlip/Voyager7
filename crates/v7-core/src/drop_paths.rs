//! Files dropped on a terminal become text for its shell: each path is
//! translated for the shell's file system view (WSL's `/mnt/c`, Cygwin's
//! `/cygdrive/c`, MSYS2's `/c`) and quoted by that shell's rules, so a file
//! name never runs as a command. Paths are joined by single spaces, as
//! Ghostty and Windows Terminal do.
extern crate alloc;
use alloc::string::String;

/// At most this many dropped items are pasted (a whole drive's selection
/// would otherwise become a paste of many megabytes).
pub const DROPPED_ITEMS_MAX: usize = 4096;
/// The profile key that overrides the detected style (ADR 0013 profile file).
pub const KEY: &str = "v7-profile-path-style";
/// The values `KEY` takes, `auto` first (the default).
pub const VALUES: [&str; 9] = [
    "auto",
    "windows",
    "cmd",
    "powershell",
    "nushell",
    "wsl",
    "cygwin",
    "msys2",
    "mingw",
];

/// How dropped paths are written for a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Style {
    /// Windows paths in double quotes when needed: a program whose syntax is
    /// unknown.
    Windows,
    /// Windows paths for cmd: double quotes, and `%` kept from expanding.
    Cmd,
    /// Windows paths in PowerShell single quotes.
    PowerShell,
    /// Windows paths in Nushell raw quotes.
    Nushell,
    /// `/mnt/c/…` (`wslpath -u`), POSIX quoting. The distribution, when the
    /// command names one, keeps `\\wsl$\NAME\…` paths of other distributions
    /// as they are.
    Wsl(Option<String>),
    /// `/cygdrive/c/…`, POSIX quoting.
    Cygwin,
    /// `/c/…` (MSYS2, Git Bash), POSIX quoting.
    Msys,
    /// `C:/…`, POSIX quoting.
    Mingw,
}

impl Style {
    /// The style a profile's `KEY` names; None for `auto` or an unknown
    /// value (the configuration reports those).
    #[must_use]
    pub fn named(value: &str) -> Option<Self> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "windows" => Self::Windows,
            "cmd" => Self::Cmd,
            "powershell" => Self::PowerShell,
            "nushell" => Self::Nushell,
            "wsl" => Self::Wsl(None),
            "cygwin" => Self::Cygwin,
            "msys2" => Self::Msys,
            "mingw" => Self::Mingw,
            _ => return None,
        })
    }
    /// The style for the shell a command line starts (its program, and for
    /// `wsl.exe` the `-d` distribution).
    #[must_use]
    pub fn detect(command: &str) -> Self {
        let program = crate::profiles::program(command).replace('/', "\\");
        let lower = program.to_ascii_lowercase();
        let (folder, file) = lower.rsplit_once('\\').unwrap_or(("", lower.as_str()));
        let stem = [".exe", ".cmd", ".bat"]
            .iter()
            .find_map(|extension| file.strip_suffix(extension))
            .unwrap_or(file);
        match stem {
            "cmd" => Self::Cmd,
            "powershell" | "pwsh" => Self::PowerShell,
            "nu" => Self::Nushell,
            "wsl" => Self::Wsl(distribution(command)),
            "msys2_shell" | "git-bash" => Self::Msys,
            "bash" | "sh" | "zsh" | "fish" | "dash" | "ksh" | "mksh" => posix(folder, stem),
            _ => Self::Windows,
        }
    }
    /// Whether the shell is a POSIX shell (POSIX paths and quoting).
    #[must_use]
    pub fn posix(&self) -> bool {
        matches!(self, Self::Wsl(_) | Self::Cygwin | Self::Msys | Self::Mingw)
    }
    /// Shown in the drop feedback and the inspector.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Cmd => "Command Prompt",
            Self::PowerShell => "PowerShell",
            Self::Nushell => "Nushell",
            Self::Wsl(_) => "WSL",
            Self::Cygwin => "Cygwin",
            Self::Msys => "MSYS2",
            Self::Mingw => "MinGW",
        }
    }
}

/// A POSIX shell by where it is installed: Windows' own `bash.exe` (or a
/// bare `bash`, which `PATH` finds there first) is WSL's.
fn posix(folder: &str, stem: &str) -> Style {
    if folder.contains("cygwin") {
        Style::Cygwin
    } else if stem == "bash" && (folder.is_empty() || folder.ends_with("\\system32")) {
        Style::Wsl(None)
    } else {
        Style::Msys
    }
}

/// `wsl.exe -d NAME` / `--distribution NAME`.
fn distribution(command: &str) -> Option<String> {
    let mut words = command.split_whitespace();
    while let Some(word) = words.next() {
        if word == "-d" || word == "--distribution" {
            return words.next().map(|name| name.trim_matches('"').into());
        }
    }
    None
}

/// Why a drop pastes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// More than `DROPPED_ITEMS_MAX` items.
    TooMany,
    /// A path with a control character, or a `"` where only double quotes
    /// can quote it: Windows never names a file so.
    Unquotable,
}

/// The text a drop of `paths` pastes into a shell of `style`.
/// # Errors
/// Too many paths, or one that cannot be quoted safely.
pub fn format(paths: &[String], style: &Style) -> Result<String, Refused> {
    if paths.len() > DROPPED_ITEMS_MAX {
        return Err(Refused::TooMany);
    }
    let mut text = String::new();
    for path in paths {
        if path.chars().any(char::is_control) {
            return Err(Refused::Unquotable);
        }
        if !text.is_empty() {
            text.push(' ');
        }
        let path = long_prefix(path);
        if style.posix() {
            // A path WSL cannot reach stays a Windows path, still quoted
            // for the POSIX shell (for the Windows programs it can run).
            posix_quote(&translate(&path, style).unwrap_or(path), &mut text);
        } else {
            windows_quote(&path, style, &mut text)?;
        }
    }
    Ok(text)
}

/// `\\?\C:\x` is `C:\x`, `\\?\UNC\server\share` is `\\server\share`.
fn long_prefix(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("\\\\?\\UNC\\") {
        return alloc::format!("\\\\{rest}");
    }
    path.strip_prefix("\\\\?\\").unwrap_or(path).into()
}

/// The POSIX path for a POSIX style; None for a Windows style, or a path
/// the style's file system cannot reach (WSL keeps other UNC paths).
fn translate(path: &str, style: &Style) -> Option<String> {
    let drive = drive(path);
    let unc = path.strip_prefix("\\\\");
    let slashed = |rest: &str| rest.replace('\\', "/");
    match style {
        Style::Windows | Style::Cmd | Style::PowerShell | Style::Nushell => None,
        Style::Wsl(name) => {
            if let Some((letter, rest)) = drive {
                return Some(alloc::format!("/mnt/{letter}{}", slashed(rest)));
            }
            wsl_share(unc?, name.as_deref()).map(|rest| slashed(&rest))
        }
        Style::Cygwin | Style::Msys => {
            let root = if *style == Style::Cygwin {
                "/cygdrive/"
            } else {
                "/"
            };
            if let Some((letter, rest)) = drive {
                return Some(alloc::format!("{root}{letter}{}", slashed(rest)));
            }
            Some(slashed(path))
        }
        Style::Mingw => Some(slashed(path)),
    }
}

/// `C:\rest` as (`c`, `\rest`).
fn drive(path: &str) -> Option<(char, &str)> {
    let mut chars = path.chars();
    let letter = chars.next()?;
    if !letter.is_ascii_alphabetic() || chars.next()? != ':' {
        return None;
    }
    let rest = path.get(2..)?;
    (rest.is_empty() || rest.starts_with('\\')).then_some((letter.to_ascii_lowercase(), rest))
}

/// `\\wsl$\NAME\rest` or `\\wsl.localhost\NAME\rest` as `\rest`, when
/// `name` is unknown (the default distribution) or the same.
fn wsl_share(unc: &str, name: Option<&str>) -> Option<String> {
    let (host, rest) = unc.split_once('\\')?;
    if !host.eq_ignore_ascii_case("wsl$") && !host.eq_ignore_ascii_case("wsl.localhost") {
        return None;
    }
    let (distro, rest) = rest.split_once('\\').unwrap_or((rest, ""));
    if name.is_some_and(|name| !name.eq_ignore_ascii_case(distro)) {
        return None;
    }
    Some(alloc::format!("\\{rest}"))
}

/// Characters every style leaves unquoted; a backslash only outside POSIX
/// shells, where it is an escape.
fn plain(path: &str, posix: bool) -> bool {
    !path.is_empty()
        && path.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '/' | ':' | '.' | '_' | '-')
                || (c == '\\' && !posix)
        })
}

/// Single quotes, which no POSIX shell expands inside; a `'` closes the
/// quote, is escaped, and reopens it.
fn posix_quote(path: &str, text: &mut String) {
    if plain(path, true) {
        text.push_str(path);
        return;
    }
    text.push('\'');
    for c in path.chars() {
        if c == '\'' {
            text.push_str("'\\''");
        } else {
            text.push(c);
        }
    }
    text.push('\'');
}

fn windows_quote(path: &str, style: &Style, text: &mut String) -> Result<(), Refused> {
    if plain(path, false) {
        text.push_str(path);
        return Ok(());
    }
    match style {
        Style::PowerShell => powershell_quote(path, text),
        Style::Nushell => nushell_quote(path, text),
        Style::Cmd => cmd_quote(path, text)?,
        _ => {
            if path.contains('"') {
                return Err(Refused::Unquotable);
            }
            text.push('"');
            text.push_str(path);
            close_quote(text);
        }
    }
    Ok(())
}

/// A closing double quote. After a backslash it would read as `\"`, a
/// literal quote, to a program's command-line parser, so that backslash
/// is doubled.
fn close_quote(text: &mut String) {
    if text.ends_with('\\') {
        text.push('\\');
    }
    text.push('"');
}

/// PowerShell's single quotes expand nothing. Any of its four single quote
/// characters ends one, so each is doubled.
fn powershell_quote(path: &str, text: &mut String) {
    text.push('\'');
    for c in path.chars() {
        text.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            text.push(c);
        }
    }
    text.push('\'');
}

/// Nushell's raw quotes: single quotes, else backticks, else a double-quoted
/// string with `\` and `"` escaped (plain `"…"` does not interpolate).
fn nushell_quote(path: &str, text: &mut String) {
    let raw = if path.contains('\'') {
        (!path.contains('`')).then_some('`')
    } else {
        Some('\'')
    };
    if let Some(quote) = raw {
        text.push(quote);
        text.push_str(path);
        text.push(quote);
        return;
    }
    text.push('"');
    for c in path.chars() {
        if c == '\\' || c == '"' {
            text.push('\\');
        }
        text.push(c);
    }
    text.push('"');
}

/// cmd's double quotes keep `& | < > ^ ( )` literal but still expand
/// `%NAME%`, and cmd has no escape for `%` at its prompt. So each `%`
/// leaves the quotes as `"^%"`: the variable name cmd then looks up starts
/// with a quote (no variable is named so), and the caret makes the `%`
/// literal. Programs see one argument: `"C:\100"^%"x"` is `C:\100%x`.
fn cmd_quote(path: &str, text: &mut String) -> Result<(), Refused> {
    if path.contains('"') {
        return Err(Refused::Unquotable);
    }
    text.push('"');
    let mut parts = path.split('%');
    if let Some(first) = parts.next() {
        text.push_str(first);
    }
    for part in parts {
        close_quote(text);
        text.push_str("^%\"");
        text.push_str(part);
    }
    close_quote(text);
    Ok(())
}
