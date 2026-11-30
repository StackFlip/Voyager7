//! URLs in terminal text, as the scheme branch of pinned Ghostty's default
//! link pattern (`src/config/url.zig`) finds them, for
//! `copy_url_to_clipboard`. Hand-written instead of a regex engine, which
//! would cost far more of the executable size budget than this.
//!
//! The pattern is `(?:SCHEME)(?:IPV6|CHAR+(?:[([]\w*[)\]])?)+(?<![,.])`:
//! a scheme, then bracketed IPv6 hosts and runs of URL characters, each run
//! optionally followed by one bracketed word such as `(video_game)`, never
//! ending in `.` or `,`. Ghostty's file path branches are in
//! [`crate::path_link`]; [`link_at`] tries both.
use core::ops::Range;

/// Ghostty's schemes, in its order (`url_schemes`).
const SCHEMES: [&str; 15] = [
    "https://",
    "http://",
    "mailto:",
    "ftp://",
    "file:",
    "ssh:",
    "git://",
    "ssh://",
    "tel:",
    "magnet:",
    "ipfs://",
    "ipns://",
    "gemini://",
    "gopher://",
    "news:",
];

/// The URL in `line`, one logical line of text, that contains the character
/// at `index`. Matches are found left to right without overlapping, as a
/// regex search iterator finds them. The URL branch alone, for its tests;
/// the app uses [`link_at`].
#[cfg(test)]
fn url_at(line: &[char], index: usize) -> Option<Range<usize>> {
    if index >= line.len() {
        return None;
    }
    let mut start = 0;
    // Each pass moves `start` forward by at least one character.
    while start <= index {
        match url_from(line, start) {
            Some(end) if index < end => return Some(start..end),
            Some(end) => start = end,
            None => start += 1,
        }
    }
    None
}

/// Ghostty's whole default link pattern (`link-url`): the URL or file path
/// ([`crate::path_link`]) in `line` containing the character at `index`,
/// with whether it is a path. At each start the URL branch is tried first,
/// as the regex alternation does.
#[must_use]
pub fn link_at(line: &[char], index: usize) -> Option<(Range<usize>, bool)> {
    if index >= line.len() {
        return None;
    }
    let mut start = 0;
    // Each pass moves `start` forward by at least one character.
    while start <= index {
        let found = url_from(line, start)
            .map(|end| (end, false))
            .or_else(|| crate::path_link::path_from(line, start).map(|end| (end, true)));
        match found {
            Some((end, path)) if index < end => return Some((start..end, path)),
            Some((end, _)) => start = end,
            None => start += 1,
        }
    }
    None
}

/// The end of a URL that starts exactly at `start`, if one does.
fn url_from(line: &[char], start: usize) -> Option<usize> {
    let body = start + scheme(line.get(start..)?)?;
    let mut end = body;
    // Every pass consumes at least one character, so the loop is bounded by
    // the line length.
    loop {
        if let Some(after) = ipv6(line, end) {
            end = after;
        } else if line.get(end).copied().is_some_and(url_char) {
            while line.get(end).copied().is_some_and(url_char) {
                end += 1;
            }
            end = bracketed_word(line, end).unwrap_or(end);
        } else {
            break;
        }
    }
    // `(?<![,.])`: backtrack to the longest end not after `.` or `,`. Those
    // are plain URL characters, so every shorter end is still a match.
    while end > body && matches!(line.get(end - 1), Some('.' | ',')) {
        end -= 1;
    }
    (end > body).then_some(end)
}

/// The length of the scheme at the start of `text`.
fn scheme(text: &[char]) -> Option<usize> {
    SCHEMES.iter().find_map(|scheme| {
        let mut length = 0;
        for expected in scheme.chars() {
            if text.get(length) != Some(&expected) {
                return None;
            }
            length += 1;
        }
        Some(length)
    })
}

/// `\w`: a Unicode letter, digit or underscore.
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `[\w\-.~:/?#@!$&*+,;=%]`
fn url_char(c: char) -> bool {
    word(c) || "-.~:/?#@!$&*+,;=%".contains(c)
}

/// `[\(\[]\w*[\)\]]` at `at`: the end after it.
fn bracketed_word(line: &[char], at: usize) -> Option<usize> {
    if !matches!(line.get(at), Some('(' | '[')) {
        return None;
    }
    let mut end = at + 1;
    while line.get(end).copied().is_some_and(word) {
        end += 1;
    }
    matches!(line.get(end), Some(')' | ']')).then_some(end + 1)
}

/// `\[[:0-9a-fA-F]+(?:[:0-9a-fA-F]*)+\](?::[0-9]+)?` at `at`: the end after it.
fn ipv6(line: &[char], at: usize) -> Option<usize> {
    if line.get(at) != Some(&'[') {
        return None;
    }
    let host = |c: char| c == ':' || c.is_ascii_hexdigit();
    let mut end = at + 1;
    while line.get(end).copied().is_some_and(host) {
        end += 1;
    }
    if end == at + 1 || line.get(end) != Some(&']') {
        return None;
    }
    end += 1;
    let digits = |from: usize| {
        let mut to = from;
        while line.get(to).is_some_and(char::is_ascii_digit) {
            to += 1;
        }
        to
    };
    if line.get(end) == Some(&':') && digits(end + 1) > end + 1 {
        end = digits(end + 1);
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate alloc;
    use alloc::{string::String, vec::Vec};
    /// The URL under the first `^` in `marks`, as text.
    fn under(text: &str, marks: &str) -> Option<String> {
        let line: Vec<char> = text.chars().collect();
        let index = marks.chars().position(|c| c == '^')?;
        url_at(&line, index).map(|range| line.get(range).unwrap_or_default().iter().collect())
    }
    /// The first URL on the line, as Ghostty's test takes the first match.
    fn first(text: &str) -> Option<String> {
        let line: Vec<char> = text.chars().collect();
        (0..line.len())
            .find_map(|index| url_at(&line, index))
            .map(|range| line.get(range).unwrap_or_default().iter().collect())
    }
    #[test]
    #[allow(clippy::too_many_lines)] // One verbatim table of Ghostty's cases.
    fn ghostty_url_regex_cases() {
        // Every scheme case of pinned Ghostty's "url regex" test, verbatim.
        for (input, expected) in [
            ("hello https://example.com world", "https://example.com"),
            (
                "https://example.com/foo(bar) more",
                "https://example.com/foo(bar)",
            ),
            (
                "https://example.com/foo(bar)baz more",
                "https://example.com/foo(bar)baz",
            ),
            (
                "Link inside (https://example.com) parens",
                "https://example.com",
            ),
            (
                "Link period https://example.com. More text.",
                "https://example.com",
            ),
            (
                "Link trailing comma https://example.com, more text.",
                "https://example.com",
            ),
            (
                "Link in double quotes \"https://example.com\" and more",
                "https://example.com",
            ),
            (
                "Link in single quotes 'https://example.com' and more",
                "https://example.com",
            ),
            (
                "some file with https://google.com https://duckduckgo.com links.",
                "https://google.com",
            ),
            (
                "and links in it. links https://yahoo.com mailto:test@example.com ssh://1.2.3.4",
                "https://yahoo.com",
            ),
            (
                "also match http://example.com non-secure links",
                "http://example.com",
            ),
            (
                "match tel://+12123456789 phone numbers",
                "tel://+12123456789",
            ),
            (
                "match with query url https://example.com?query=1&other=2 and more text.",
                "https://example.com?query=1&other=2",
            ),
            (
                "url with dashes [mode 2027](https://github.com/contour-terminal/terminal-unicode-core) for better unicode support",
                "https://github.com/contour-terminal/terminal-unicode-core",
            ),
            ("dot.http://example.com", "http://example.com"),
            (
                "weird characters https://example.com/~user/?query=1&other=2#hash and more",
                "https://example.com/~user/?query=1&other=2#hash",
            ),
            (
                "square brackets https://example.com/[foo] and more",
                "https://example.com/[foo]",
            ),
            (
                "[13]:TooManyStatements: TempFile#assign_temp_file_to_entity has approx 7 statements [https://example.com/docs/Too-Many-Statements.md]",
                "https://example.com/docs/Too-Many-Statements.md",
            ),
            ("match ftp://example.com ftp links", "ftp://example.com"),
            ("match file://example.com file links", "file://example.com"),
            ("match ssh://example.com ssh links", "ssh://example.com"),
            ("match git://example.com git links", "git://example.com"),
            ("match tel:+18005551234 tel links", "tel:+18005551234"),
            (
                "match magnet:?xt=urn:btih:1234567890 magnet links",
                "magnet:?xt=urn:btih:1234567890",
            ),
            (
                "match ipfs://QmSomeHashValue ipfs links",
                "ipfs://QmSomeHashValue",
            ),
            (
                "match ipns://QmSomeHashValue ipns links",
                "ipns://QmSomeHashValue",
            ),
            (
                "match gemini://example.com gemini links",
                "gemini://example.com",
            ),
            (
                "match gopher://example.com gopher links",
                "gopher://example.com",
            ),
            (
                "match news:comp.infosystems.www.servers.unix news links",
                "news:comp.infosystems.www.servers.unix",
            ),
            (
                "Serving HTTP on :: port 8000 (http://[::]:8000/)",
                "http://[::]:8000/",
            ),
            (
                "IPv6 address https://[2001:db8::1]:8080/path",
                "https://[2001:db8::1]:8080/path",
            ),
            ("IPv6 localhost http://[::1]:3000", "http://[::1]:3000"),
            (
                "Complex IPv6 https://[2001:db8:85a3:8d3:1319:8a2e:370:7348]:443/",
                "https://[2001:db8:85a3:8d3:1319:8a2e:370:7348]:443/",
            ),
            (
                "IPv6 with path https://[2001:db8::1]/path/to/resource",
                "https://[2001:db8::1]/path/to/resource",
            ),
            (
                "IPv6 with query https://[2001:db8::1]:8080/api?param=value&other=123",
                "https://[2001:db8::1]:8080/api?param=value&other=123",
            ),
            (
                "IPv6 compressed http://[2001:db8::]:80/",
                "http://[2001:db8::]:80/",
            ),
            (
                "IPv6 multiple zeros http://[2001:0:0:0:0:0:0:1]",
                "http://[2001:0:0:0:0:0:0:1]",
            ),
            (
                "IPv6 link-local https://[fe80::1234:5678:9abc]",
                "https://[fe80::1234:5678:9abc]",
            ),
            (
                "IPv6 multicast http://[ff02::1]/stream",
                "http://[ff02::1]/stream",
            ),
            (
                "IPv6 in markdown [link](http://[2001:db8::1]/docs)",
                "http://[2001:db8::1]/docs",
            ),
        ] {
            assert_eq!(first(input).as_deref(), Some(expected), "{input}");
        }
    }
    #[test]
    fn more_shapes() {
        for (input, expected) in [
            (
                "https://en.wikipedia.org/wiki/Rust_(video_game)",
                "https://en.wikipedia.org/wiki/Rust_(video_game)",
            ),
            ("https://example.com...", "https://example.com"),
            ("mailto:a@example.com", "mailto:a@example.com"),
            (
                "file:///C:/Users/x/notes.txt",
                "file:///C:/Users/x/notes.txt",
            ),
            ("http://[::1]:x", "http://[::1]:x"),
            ("https://example.com/ünïcödé", "https://example.com/ünïcödé"),
            ("https://example.com/a%20b", "https://example.com/a%20b"),
            // `,` and `:` are URL characters, so the next scheme continues it.
            (
                "https://a.example,http://b.example",
                "https://a.example,http://b.example",
            ),
        ] {
            assert_eq!(first(input).as_deref(), Some(expected), "{input}");
        }
    }
    #[test]
    fn surroundings_and_non_matches() {
        assert_eq!(
            under("see (https://example.com) now", "          ^").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            under("[docs](https://example.com/x).", "                  ^").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            under("go to https://a.example, then", "        ^").as_deref(),
            Some("https://a.example")
        );
        // A scheme inside a word still starts a URL.
        assert_eq!(under("xhttps://example.com", "^"), None);
        assert_eq!(
            under("xhttps://example.com", " ^").as_deref(),
            Some("https://example.com")
        );
        // The pointer on the text around a URL finds nothing.
        assert_eq!(under("see https://example.com", "^"), None);
        assert_eq!(under("https://example.com.", "                   ^"), None);
        // Schemes need a body; `.` and `,` alone are not one.
        for none in [
            "https://",
            "https://.",
            "mailto:,",
            "http:/x",
            "HTTPS://example.com",
            "www.example.com",
        ] {
            assert_eq!(first(none), None, "{none}");
        }
        assert_eq!(url_at(&[], 0), None);
    }
    #[test]
    fn several_urls_on_one_line() {
        let text = "a https://one.example b http://two.example/x c";
        assert_eq!(
            under(text, "            ^").as_deref(),
            Some("https://one.example")
        );
        assert_eq!(
            under(text, "                                  ^").as_deref(),
            Some("http://two.example/x")
        );
        assert_eq!(under(text, "                      ^"), None);
    }
}
