//! Ghostty's link rules around the URL finder (`url`): when the mouse
//! hovers links (`Surface.zig` `mouseRefreshLinks`, `mouseModsWithCapture`)
//! and which targets open from terminal output (`UntrustedURL.swift`).
extern crate alloc;
use alloc::string::String;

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

/// What to do with a link target clicked in terminal output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// A web or mail link: open it.
    Allow,
    /// Another scheme or a local file: ask first, Cancel by default.
    Confirm,
    /// Never open; the reason to show.
    Deny(&'static str),
}

/// Ghostty's policy for links from terminal output (`UntrustedURL`, which
/// its macOS app applies to every clicked link): http(s) with a host and
/// mailto with an address open; other schemes ask; scheme-less targets and
/// invisible or line-breaking characters are blocked. Local files that
/// Ghostty classifies by type are blocked here when they would run code
/// (by extension, as Windows chooses the handler), or name a remote host,
/// which Windows would reach over the network.
#[must_use]
pub fn open(target: &str) -> Open {
    const MALFORMED: Open = Open::Deny("The target is not an absolute URL with a scheme.");
    if target.chars().any(unsafe_char) {
        return Open::Deny("The target contains invisible or line-breaking characters.");
    }
    let scheme = before(target, b":");
    let rest = target.get(scheme.len() + 1..).unwrap_or_default();
    let bytes = scheme.as_bytes();
    // One letter is a Windows drive (`C:\x`), a path to the shell.
    if scheme.len() == target.len()
        || bytes.len() < 2
        || !bytes.first().is_some_and(u8::is_ascii_alphabetic)
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b))
    {
        return MALFORMED;
    }
    let is = |name: &str| scheme.eq_ignore_ascii_case(name);
    let authority = rest.strip_prefix("//").map(|r| before(r, b"/?#"));
    if is("http") || is("https") {
        // The host, without userinfo or port.
        let host = authority.map(|a| a.rsplit('@').next().unwrap_or_default());
        if host.is_some_and(|h| !h.is_empty() && !h.starts_with(':')) {
            Open::Allow
        } else {
            Open::Deny("The web target does not contain a valid host.")
        }
    } else if is("mailto") {
        if before(rest, b"?").is_empty() {
            MALFORMED
        } else {
            Open::Allow
        }
    } else if !is("file") {
        Open::Confirm
    } else if before(rest, b"?#").len() != rest.len() {
        MALFORMED
    } else if authority.is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost")) {
        Open::Deny("The local target names another computer.")
    } else {
        let name = rest.rsplit(['/', '\\']).next().unwrap_or_default();
        let extension = name.rsplit('.').next().filter(|e| e.len() < name.len());
        if extension.is_some_and(|x| RUNS_CODE.split(' ').any(|e| e.eq_ignore_ascii_case(x))) {
            Open::Deny("Opening this local target could execute code.")
        } else {
            Open::Confirm
        }
    }
}

/// `text` up to the first of the ASCII `stops`.
fn before<'a>(text: &'a str, stops: &[u8]) -> &'a str {
    let end = text
        .bytes()
        .position(|b| stops.contains(&b))
        .unwrap_or(text.len());
    text.get(..end).unwrap_or_default()
}

/// Extensions Windows runs or installs rather than shows.
const RUNS_CODE: &str = "exe com bat cmd scr pif lnk url hta js jse vbs vbe wsf wsh wsc ps1 psm1 msi msp mst cpl jar reg inf application appref-ms gadget msc settingcontent-ms library-ms search-ms scf chm";

/// Ghostty's unsafe characters: C0/C1 controls, bidirectional and
/// zero-width marks, line and paragraph separators, word joiner and BOM.
fn unsafe_char(c: char) -> bool {
    matches!(u32::from(c),
        0..=0x1f | 0x7f..=0x9f | 0x61c | 0x200b..=0x200f | 0x202a..=0x202e
        | 0x2066..=0x2069 | 0x2028 | 0x2029 | 0x2060 | 0xfeff)
}

/// The target on one line for a dialog: unsafe characters show as U+FFFD
/// (Ghostty writes them out as `\u{XXXX}`).
#[must_use]
pub fn display(target: &str) -> String {
    target
        .chars()
        .map(|c| if unsafe_char(c) { '\u{fffd}' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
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
    fn untrusted_url_policy() {
        for allowed in [
            "https://example.com",
            "HTTP://example.com:8080/x?y#z",
            "https://user@example.com/",
            "http://[::1]:80/",
            "mailto:someone@example.com",
        ] {
            assert_eq!(open(allowed), Open::Allow, "{allowed}");
        }
        for confirmed in [
            "ssh://host",
            "ftp://example.com/a",
            "ms-settings:display",
            "file:///C:/Users/x/notes.txt",
            "file://localhost/C:/dir/",
            "file:C:/dir",
            "v7linktest:hello",
        ] {
            assert_eq!(open(confirmed), Open::Confirm, "{confirmed}");
        }
        for denied in [
            "",
            "example.com",
            "/tmp/x",
            "C:\\x.txt",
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
            "file:///C:/Windows/System32/calc.exe",
            "file:///C:/x/RUN.BAT",
            "file:///C:/x/a.Lnk",
            "file:C:\\x\\a.ps1",
            "file://server/share/a.txt",
            "file:///C:/a.txt?x",
            "file:///C:/a.txt#x",
        ] {
            assert!(matches!(open(denied), Open::Deny(_)), "{denied:?}");
        }
    }
    #[test]
    fn display_escapes_unsafe_characters() {
        assert_eq!(display("a\u{202e}b\nc"), "a\u{fffd}b\u{fffd}c");
        assert_eq!(display("https://example.com"), "https://example.com");
    }
}
