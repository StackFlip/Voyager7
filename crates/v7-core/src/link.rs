//! Ghostty's link rules around the URL finder (`url`): when the mouse
//! hovers links (`Surface.zig` `mouseRefreshLinks`, `mouseModsWithCapture`)
//! and what a click opens: Ghostty's Linux behaviour on Windows and Linux
//! (`open`), its macOS `UntrustedURL` policy on macOS (`untrusted`).

/// Whether links under the mouse are live with these mouse or key
/// modifiers (shift 1, ctrl 2, alt 4, super 8). Ghostty's default link and
/// OSC 8 hyperlinks need exactly Ctrl. While the program receives mouse
/// reports (`reporting`), links are looked up only with Shift held and not
/// captured by the program, and that Shift is then ignored.
#[must_use]
pub fn hover(mods: u16, reporting: bool, shift_captured: bool) -> bool {
    let mods = mods & 15;
    if reporting {
        !shift_captured && mods == 3
    } else {
        mods == 2
    }
}

/// Ghostty's `link-previews`: which hovered links show their target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Previews {
    /// Every link (`true`, the default).
    #[default]
    All,
    /// None (`false`).
    Never,
    /// OSC 8 hyperlinks only, whose text can differ from the target.
    Osc8,
}
impl Previews {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "" | "true" => Self::All,
            "false" => Self::Never,
            "osc8" => Self::Osc8,
            _ => return None,
        })
    }
    /// Whether a hovered link shows its target.
    #[must_use]
    pub fn shows(self, osc8: bool) -> bool {
        match self {
            Self::All => true,
            Self::Never => false,
            Self::Osc8 => osc8,
        }
    }
}

/// What a clicked link does on Windows (and Linux).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open<'a> {
    /// Open it with the application registered for it.
    Allow,
    /// A local target without a file type: open it only if this path is an
    /// existing folder, since Windows would otherwise look for a program of
    /// that name to run.
    Folder(&'a str),
    /// Do not open it; the reason.
    Deny(&'static str),
}

/// Ghostty on Linux opens every clicked link at once, without asking:
/// `file://` and absolute paths through `xdg-open`, anything else through
/// the desktop's `OpenURI` portal (GTK `openUrl`). `xdg-open` opens a file in
/// its application but never runs a program, and a `file:` link never
/// reaches another computer. Windows' `ShellExecute` "open" does both, so
/// the same meaning on Windows refuses the two: local targets that Windows
/// would run (by file type, or a name without one that is not a folder) and
/// local targets on another computer (`file://server/…`, `\\server\…`).
#[must_use]
pub fn open(target: &str) -> Open<'_> {
    const REMOTE: Open = Open::Deny(
        "This link names a file on another computer. On Linux, Ghostty opens file links only on this computer.",
    );
    let path = match scheme(target) {
        Some((name, rest)) if name.eq_ignore_ascii_case("file") => match rest.strip_prefix("//") {
            Some(authority) => {
                let host = before(authority, b"/");
                if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
                    return REMOTE;
                }
                authority.get(host.len()..).unwrap_or_default()
            }
            None => rest,
        },
        Some(_) => return Open::Allow,
        None if target.starts_with("\\\\") || target.starts_with("//") => return REMOTE,
        None => target,
    };
    // `/C:/x` from a file URL is the path `C:/x`.
    let path = path
        .strip_prefix('/')
        .filter(|p| p.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(path);
    let name = before(path, b"?#")
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    match name
        .rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty())
    {
        Some(extension) if !runs_code(extension) => Open::Allow,
        None => Open::Folder(path),
        Some(_) => Open::Deny(RUNS_PROGRAM),
    }
}

/// Why a target Windows would run is not opened.
pub const RUNS_PROGRAM: &str = "Windows would run this as a program. Voyager7 opens links in their application but, like xdg-open on Linux, never runs a program from terminal output.";

/// A URL scheme of two or more characters and the text after its colon
/// (one letter is a Windows drive, `C:\x`).
fn scheme(target: &str) -> Option<(&str, &str)> {
    let scheme = before(target, b":");
    let bytes = scheme.as_bytes();
    (scheme.len() < target.len()
        && bytes.len() >= 2
        && bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b)))
    .then(|| (scheme, target.get(scheme.len() + 1..).unwrap_or_default()))
}

/// `text` up to the first of the ASCII `stops`.
fn before<'a>(text: &'a str, stops: &[u8]) -> &'a str {
    let end = text
        .bytes()
        .position(|b| stops.contains(&b))
        .unwrap_or(text.len());
    text.get(..end).unwrap_or_default()
}

/// File types Windows runs or installs rather than shows.
fn runs_code(extension: &str) -> bool {
    "exe com bat cmd scr pif lnk url hta js jse vbs vbe wsf wsh wsc ps1 psm1 msi msp mst cpl jar reg inf application appref-ms gadget msc settingcontent-ms library-ms search-ms scf chm"
        .split(' ')
        .any(|e| e.eq_ignore_ascii_case(extension))
}

/// Ghostty's macOS policy for links from terminal output
/// (`Helpers/UntrustedURL.swift`), for a macOS build only: http(s) with a
/// host and mailto with an address open; other schemes ask first;
/// scheme-less targets, invisible or line-breaking characters, `file:`
/// links with a query, a fragment or another host, and known executable
/// file types are blocked. The macOS app must also check that a `file:`
/// target exists and is not marked executable, as Ghostty does.
#[cfg(any(target_os = "macos", test))]
pub mod untrusted {
    extern crate alloc;
    use super::{before, scheme};
    use alloc::string::String;

    /// What to do with a clicked link.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Decision {
        Allow,
        /// Ask first, Cancel by default ("Open Link from Terminal Output?").
        Confirm,
        /// Never open; the reason to show.
        Deny(&'static str),
    }

    #[must_use]
    pub fn decision(target: &str) -> Decision {
        const MALFORMED: Decision =
            Decision::Deny("The target is not an absolute URL with a scheme.");
        if target.chars().any(unsafe_char) {
            return Decision::Deny("The target contains invisible or line-breaking characters.");
        }
        let Some((scheme, rest)) = scheme(target) else {
            return MALFORMED;
        };
        let is = |name: &str| scheme.eq_ignore_ascii_case(name);
        let authority = rest.strip_prefix("//").map(|r| before(r, b"/?#"));
        if is("http") || is("https") {
            // The host, without userinfo or port.
            let host = authority.map(|a| a.rsplit('@').next().unwrap_or_default());
            if host.is_some_and(|h| !h.is_empty() && !h.starts_with(':')) {
                Decision::Allow
            } else {
                Decision::Deny("The web target does not contain a valid host.")
            }
        } else if is("mailto") {
            if before(rest, b"?").is_empty() {
                MALFORMED
            } else {
                Decision::Allow
            }
        } else if !is("file") {
            Decision::Confirm
        } else if before(rest, b"?#").len() != rest.len()
            || authority.is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost"))
        {
            MALFORMED
        } else {
            let name = rest.rsplit('/').next().unwrap_or_default();
            let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
            if UNSAFE_EXTENSIONS
                .split(' ')
                .any(|e| e.eq_ignore_ascii_case(extension))
            {
                Decision::Deny("Opening this local target could execute code.")
            } else {
                Decision::Allow
            }
        }
    }

    /// Ghostty's `unsafePathExtensions`.
    const UNSAFE_EXTENSIONS: &str = "action app applescript class command desktop inetloc jar mobileconfig mpkg pkg scpt terminal tool url webloc workflow";

    /// Ghostty's unsafe characters: C0/C1 controls, bidirectional and
    /// zero-width marks, line and paragraph separators, word joiner and BOM.
    fn unsafe_char(c: char) -> bool {
        matches!(u32::from(c),
            0..=0x1f | 0x7f..=0x9f | 0x61c | 0x200b..=0x200f | 0x202a..=0x202e
            | 0x2066..=0x2069 | 0x2028 | 0x2029 | 0x2060 | 0xfeff)
    }

    /// The target on one line for a dialog, unsafe characters written out
    /// as `\u{XXXX}` as Ghostty shows them.
    #[must_use]
    pub fn display(target: &str) -> String {
        let mut text = String::with_capacity(target.len());
        for c in target.chars() {
            if unsafe_char(c) {
                let _ = core::fmt::Write::write_fmt(
                    &mut text,
                    format_args!("\\u{{{:X}}}", u32::from(c)),
                );
            } else {
                text.push(c);
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::untrusted::{Decision, decision, display};
    use super::*;
    #[test]
    fn hover_needs_exactly_ctrl() {
        assert!(hover(2, false, false));
        // Caps Lock and sides are not binding modifiers.
        assert!(hover(2 | 16 | 128, false, false));
        for mods in [0, 1, 3, 6, 10] {
            assert!(!hover(mods, false, false), "{mods}");
        }
        // A program reading the mouse: only Ctrl+Shift, Shift not captured.
        assert!(!hover(2, true, false));
        assert!(hover(3, true, false));
        assert!(!hover(3, true, true));
        assert!(!hover(7, true, false));
    }
    #[test]
    fn linux_behaviour_opens_everything_windows_would_not_run() {
        for allowed in [
            "https://example.com",
            "https:relative",
            "https://example.com/\u{202e}fdp.exe",
            "mailto:",
            "ssh://host",
            "ms-settings:display",
            "v7linktest:hello",
            "file:///C:/Users/x/notes.txt",
            "FILE://localhost/C:/x/report.pdf",
            "file:C:/x/a.txt?x",
            "C:\\x\\notes.txt",
            "/tmp/x.log",
            "docs/readme.md",
        ] {
            assert_eq!(open(allowed), Open::Allow, "{allowed}");
        }
        for (folder, path) in [
            ("file:///C:/Users/", "C:/Users/"),
            ("file://localhost/C:/dir", "C:/dir"),
            (
                "file:///C:/Windows/System32/calc",
                "C:/Windows/System32/calc",
            ),
            ("C:\\Users", "C:\\Users"),
            ("calc", "calc"),
            ("notes.", "notes."),
            ("", ""),
        ] {
            assert_eq!(open(folder), Open::Folder(path), "{folder}");
        }
        for denied in [
            "file:///C:/Windows/System32/calc.exe",
            "file:///C:/x/RUN.BAT",
            "file:///C:/x/a.Lnk",
            "file:C:\\x\\a.ps1",
            "C:\\x\\setup.msi",
            "tool.cmd",
            "file://server/share/a.txt",
            "\\\\server\\share\\a.txt",
            "//server/share/a.txt",
        ] {
            assert!(matches!(open(denied), Open::Deny(_)), "{denied:?}");
        }
    }
    #[test]
    fn macos_untrusted_url_policy() {
        for allowed in [
            "https://example.com",
            "HTTP://example.com:8080/x?y#z",
            "https://user@example.com/",
            "http://[::1]:80/",
            "mailto:someone@example.com",
            "file:///Users/x/notes.txt",
            "file://localhost/Users/x/",
        ] {
            assert_eq!(decision(allowed), Decision::Allow, "{allowed}");
        }
        for confirmed in ["ssh://host", "ftp://example.com/a", "v7linktest:hello"] {
            assert_eq!(decision(confirmed), Decision::Confirm, "{confirmed}");
        }
        for denied in [
            "",
            "example.com",
            "/tmp/x",
            "1http://x",
            "https:relative",
            "https://",
            "https:///path",
            "https://user@/",
            "mailto:",
            "mailto:?subject=x",
            "https://example.com/\u{202e}fdp.exe",
            "https://exa\u{200b}mple.com",
            "https://example.com/\nx",
            "file:///Applications/Calculator.app",
            "file:///tmp/x.command",
            "file:///tmp/a.Terminal",
            "file://server/share/a.txt",
            "file:///tmp/a.txt?x",
            "file:///tmp/a.txt#x",
        ] {
            assert!(matches!(decision(denied), Decision::Deny(_)), "{denied:?}");
        }
    }
    #[test]
    fn display_escapes_unsafe_characters() {
        assert_eq!(display("a\u{202e}b\nc"), "a\\u{202E}b\\u{A}c");
        assert_eq!(display("https://example.com"), "https://example.com");
    }
}
