//! File paths in terminal text: the two path branches of pinned Ghostty's
//! default link pattern (`src/config/url.zig`), which `link-url` turns on
//! with the URL branch ([`crate::url`]), hand-written as that one is.
//!
//! Branch 2 is a rooted or dot-relative path (`/`, `./`, `../`, `~/`,
//! `$VAR/`, `.dir/`) whose segments may hold single spaces; branch 3 a bare
//! relative path with a dot somewhere (`src/main.rs`). Neither ends in `:`.
//! On Windows the same rules also take `\` as a separator and a drive
//! (`C:\`, `C:/`) as a root, as Windows Terminal and `ConEmu` find them.
//! A trailing `:LINE` or `:LINE:COL` stays in the match (Ghostty) and
//! [`location`] splits it off for opening.
extern crate alloc;

/// The path in `line` that contains the character at `index`, found left to
/// right without overlapping, as a regex search iterator finds matches. The
/// path branches alone, for their tests; the app uses [`crate::url::link_at`].
#[cfg(test)]
fn path_at(line: &[char], index: usize) -> Option<core::ops::Range<usize>> {
    if index >= line.len() {
        return None;
    }
    let mut start = 0;
    while start <= index {
        match path_from(line, start) {
            Some(end) if index < end => return Some(start..end),
            Some(end) => start = end,
            None => start += 1,
        }
    }
    None
}

/// The end of a path that starts exactly at `start`: branch 2, else 3.
#[must_use]
pub fn path_from(line: &[char], start: usize) -> Option<usize> {
    rooted(line, start).or_else(|| bare(line, start))
}

/// `\w`.
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
/// `[\w\-.~:\/?#@!$&*+;=%]`, and `\` for Windows.
fn path_char(c: char) -> bool {
    word(c) || "-.~:/?#@!$&*+;=%\\".contains(c)
}
fn separator(c: Option<&char>) -> bool {
    matches!(c, Some('/' | '\\'))
}
fn at(line: &[char], i: usize) -> Option<char> {
    line.get(i).copied()
}
/// `i` minus one, as an option: the character before `i`.
fn before(line: &[char], i: usize) -> Option<char> {
    i.checked_sub(1).and_then(|b| at(line, b))
}
/// The end of the run of path characters from `i`.
fn run(line: &[char], mut i: usize) -> usize {
    while at(line, i).is_some_and(path_char) {
        i += 1;
    }
    i
}
/// `(?=P*\.)` at `i`.
fn dotted(line: &[char], i: usize) -> bool {
    line.get(i..run(line, i)).is_some_and(|r| r.contains(&'.'))
}
/// `[\w][\w\-.]*[/\\]` at `i`: the end after the separator.
fn segment(line: &[char], i: usize) -> Option<usize> {
    if !at(line, i).is_some_and(word) {
        return None;
    }
    let mut end = i + 1;
    while at(line, end).is_some_and(|c| word(c) || c == '-' || c == '.') {
        end += 1;
    }
    separator(line.get(end)).then_some(end + 1)
}

/// Branch 2's prefix at `start`: the end after it.
fn rooted_prefix(line: &[char], start: usize) -> Option<usize> {
    let c = at(line, start)?;
    let next = line.get(start + 1);
    let after_word = before(line, start).is_some_and(word);
    match c {
        // `..\/` and `.\/`
        '.' if next == Some(&'.') && separator(line.get(start + 2)) => Some(start + 3),
        '.' if separator(next) => Some(start + 2),
        // `\.[\w][\w\-.]*\/`
        '.' => segment(line, start + 1),
        // `(?<!\w)~\/`
        '~' if !after_word && separator(next) => Some(start + 2),
        // `(?<![\w~\/])\/(?!\/)`
        '/' if !before(line, start).is_some_and(|b| word(b) || b == '~' || b == '/')
            && next != Some(&'/') =>
        {
            Some(start + 1)
        }
        // A Windows drive: `(?<!\w)[A-Za-z]:[\\/]`.
        c if c.is_ascii_alphabetic()
            && !after_word
            && next == Some(&':')
            && separator(line.get(start + 2)) =>
        {
            Some(start + 3)
        }
        _ => variable_prefix(line, start),
    }
}
/// `(?:[\w][\w\-.]*\/)*(?<!\w)\$[A-Za-z_]\w*\/` at `start`.
fn variable_prefix(line: &[char], start: usize) -> Option<usize> {
    // Bounded: each pass consumes one segment of the line.
    let mut i = start;
    loop {
        if at(line, i) == Some('$') && !before(line, i).is_some_and(word) {
            let first = at(line, i + 1)?;
            if !(first.is_ascii_alphabetic() || first == '_') {
                return None;
            }
            let mut end = i + 2;
            while at(line, end).is_some_and(word) {
                end += 1;
            }
            return separator(line.get(end)).then_some(end + 1);
        }
        i = segment(line, i)?;
    }
}
/// One space segment of branch 2 at `i` (on the space): its end, or None.
/// `(?<!:) (?!\w+://)(?!\.{0,2}/)(?!~/)` then `P*[/.]` when `dotted`
/// (the longest run ending in `/` or `.`), else `P+`.
fn space_segment(line: &[char], i: usize, dotted: bool) -> Option<usize> {
    if at(line, i) != Some(' ') || before(line, i) == Some(':') {
        return None;
    }
    let body = i + 1;
    // (?!\w+://)
    let mut w = body;
    while at(line, w).is_some_and(word) {
        w += 1;
    }
    if w > body
        && at(line, w) == Some(':')
        && at(line, w + 1) == Some('/')
        && at(line, w + 2) == Some('/')
    {
        return None;
    }
    // (?!\.{0,2}[/\\]) and (?!~[/\\])
    let mut d = body;
    while d < body + 2 && at(line, d) == Some('.') {
        d += 1;
    }
    if separator(line.get(d)) || (at(line, body) == Some('~') && separator(line.get(body + 1))) {
        return None;
    }
    let end = run(line, body);
    if dotted {
        // Backtrack to the last `/` or `.` of the run.
        let mut last = end;
        while last > body && !matches!(at(line, last - 1), Some('/' | '.' | '\\')) {
            last -= 1;
        }
        (last > body).then_some(last)
    } else {
        (end > body).then_some(end)
    }
}
/// Whether `line[start..end]` ends in `:DIGITS`.
fn located(line: &[char], start: usize, end: usize) -> bool {
    let mut i = end;
    while i > start && at(line, i - 1).is_some_and(|c| c.is_ascii_digit()) {
        i -= 1;
    }
    i < end && i > start && at(line, i - 1) == Some(':')
}
/// `(?<!:)`: back off trailing colons, never below `floor`.
fn no_trailing_colon(line: &[char], floor: usize, mut end: usize) -> Option<usize> {
    while end > floor && at(line, end - 1) == Some(':') {
        end -= 1;
    }
    (end > floor).then_some(end)
}
/// Branch 2 at `start`.
fn rooted(line: &[char], start: usize) -> Option<usize> {
    let body = rooted_prefix(line, start)?;
    let dotted = dotted(line, body);
    let mut end = run(line, body);
    if end == body {
        return None;
    }
    // Bounded: each space segment consumes at least two characters. A path
    // that already ends in `:LINE` or `:LINE:COL` takes no more words
    // (Voyager7: `C:\x\config:3:1 and` is the file `config`, line 3).
    while !located(line, body, end)
        && let Some(next) = space_segment(line, end, dotted)
    {
        end = next;
    }
    no_trailing_colon(line, body, end)
}
/// Branch 3 at `start`: `(?=P*\.)(?<!\$\d*)(?<!\w)[\w][\w\-.]*\/P+(?<!:)`.
fn bare(line: &[char], start: usize) -> Option<usize> {
    if !dotted(line, start) || before(line, start).is_some_and(word) {
        return None;
    }
    // (?<!\$\d*): no `$` before, past any digits.
    let mut b = start;
    while b > 0 && at(line, b - 1).is_some_and(|c| c.is_ascii_digit()) {
        b -= 1;
    }
    if before(line, b) == Some('$') {
        return None;
    }
    let body = segment(line, start)?;
    let end = run(line, body);
    if end == body {
        return None;
    }
    no_trailing_colon(line, body, end)
}

/// A path as matched, split into the file and its `:LINE` or `:LINE:COL`
/// (one-based) when it ends with them.
#[must_use]
pub fn location(text: &str) -> (&str, Option<(u32, Option<u32>)>) {
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    if let Some((rest, last)) = text.rsplit_once(':')
        && let Some(last) = number(last)
    {
        if let Some((file, line)) = rest.rsplit_once(':')
            && let Some(line) = number(line)
            && !file.is_empty()
            && !drive_only(file)
        {
            return (file, Some((line, Some(last))));
        }
        if !rest.is_empty() && !drive_only(rest) {
            return (rest, Some((last, None)));
        }
    }
    (text, None)
}
/// The Windows path a matched path names, its `:LINE:COL` dropped:
/// `~` is `home`, a leading `$VAR` is that variable, `/c/x` (MSYS2, Git
/// Bash, Cygwin's `/cygdrive/c/x`) is `C:\x`, another rooted path is on
/// the directory's drive, and a relative one is in `directory`. None when
/// it needs a directory or variable there is none of.
#[must_use]
pub fn resolve(
    text: &str,
    directory: Option<&str>,
    home: &str,
    variable: impl Fn(&str) -> Option<alloc::string::String>,
) -> Option<alloc::string::String> {
    use alloc::string::String;
    let (path, _) = location(text);
    let path = path.replace('/', "\\");
    let join = |base: &str, rest: &str| {
        let mut joined = String::from(base.trim_end_matches('\\'));
        joined.push('\\');
        joined.push_str(rest);
        joined
    };
    let bytes = path.as_bytes();
    if bytes.get(1) == Some(&b':') && bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return Some(path);
    }
    if let Some(rest) = path.strip_prefix("~\\") {
        return (!home.is_empty()).then(|| join(home, rest));
    }
    if let Some(rest) = path.strip_prefix('$') {
        let (name, rest) = rest.split_once('\\').unwrap_or((rest, ""));
        return variable(name).map(|value| join(&value, rest));
    }
    if let Some(rooted) = path.strip_prefix('\\') {
        let rooted = rooted.strip_prefix("cygdrive\\").unwrap_or(rooted);
        let (first, rest) = rooted.split_once('\\').unwrap_or((rooted, ""));
        if first.len() == 1 && first.bytes().all(|b| b.is_ascii_alphabetic()) {
            let mut drive = first.to_ascii_uppercase();
            drive.push_str(":\\");
            drive.push_str(rest);
            return Some(drive);
        }
        let drive = directory?.get(..2).filter(|d| d.ends_with(':'))?;
        return Some(join(drive, rooted));
    }
    Some(join(directory?, &path))
}
/// `C` of `C:\…`: a drive letter, not a file.
fn drive_only(text: &str) -> bool {
    text.len() == 1 && text.bytes().all(|b| b.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{string::String, vec::Vec};

    /// The first path on the line, as Ghostty's test takes the first match.
    fn first(text: &str) -> Option<String> {
        let line: Vec<char> = text.chars().collect();
        let mut start = 0;
        while start < line.len() {
            if let Some(end) = path_from(&line, start) {
                return Some(line.get(start..end).unwrap_or_default().iter().collect());
            }
            start += 1;
        }
        None
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One verbatim table of Ghostty's cases.
    fn ghostty_path_cases() {
        // Every path case of pinned Ghostty's "url regex" test, verbatim.
        for (input, expected) in [
            (
                "/Users/ghostty.user/code/example.py",
                "/Users/ghostty.user/code/example.py",
            ),
            (
                "/Users/ghostty.user/code/../example.py",
                "/Users/ghostty.user/code/../example.py",
            ),
            (
                "/Users/ghostty.user/code/../example.py hello world",
                "/Users/ghostty.user/code/../example.py",
            ),
            ("../example.py", "../example.py"),
            ("../example.py ", "../example.py"),
            ("first time ../example.py contributor ", "../example.py"),
            (
                "[link](/home/user/ghostty.user/example)",
                "/home/user/ghostty.user/example",
            ),
            ("./spaces-end.   ", "./spaces-end."),
            ("./space middle", "./space middle"),
            ("../test folder/file.txt", "../test folder/file.txt"),
            ("/tmp/test folder/file.txt", "/tmp/test folder/file.txt"),
            ("/tmp/test  folder/file.txt", "/tmp/test"),
            (
                "diff --git a/src/font/shaper/harfbuzz.zig b/src/font/shaper/harfbuzz.zig",
                "a/src/font/shaper/harfbuzz.zig",
            ),
            ("/tmp/foo /tmp/bar", "/tmp/foo"),
            ("/tmp/foo.txt /tmp/bar.txt", "/tmp/foo.txt"),
            ("src/config/url.zig", "src/config/url.zig"),
            ("app/folder/file.rb:1", "app/folder/file.rb:1"),
            ("modified:   src/config/url.zig", "src/config/url.zig"),
            (
                "lib/ghostty/terminal.zig:42:10",
                "lib/ghostty/terminal.zig:42:10",
            ),
            ("some-pkg/src/file.txt more text", "some-pkg/src/file.txt"),
            ("src/foo.c,baz.txt", "src/foo.c"),
            ("~/foo/bar.txt", "~/foo/bar.txt"),
            ("open ~/Documents/notes.md please", "~/Documents/notes.md"),
            ("~/.config/ghostty/config", "~/.config/ghostty/config"),
            (
                "directory: ~/src/ghostty-org/ghostty",
                "~/src/ghostty-org/ghostty",
            ),
            ("$HOME/src/config/url.zig", "$HOME/src/config/url.zig"),
            (
                "project dir: $PWD/src/ghostty/main.zig",
                "$PWD/src/ghostty/main.zig",
            ),
            ("foo/$BAR/baz", "foo/$BAR/baz"),
            (".foo/bar/$VAR", ".foo/bar/$VAR"),
            (".config/ghostty/config", ".config/ghostty/config"),
            (
                "loaded from .local/share/ghostty/state.db now",
                ".local/share/ghostty/state.db",
            ),
            ("../some/where", "../some/where"),
            (
                "  - shared/src/foo/SomeItem.m:12, shared/src/",
                "shared/src/foo/SomeItem.m:12",
            ),
            ("foo.local/share", "foo.local/share"),
            ("2024/report.txt", "2024/report.txt"),
            ("./foo bar,baz", "./foo bar"),
            ("/tmp/foo bar,baz", "/tmp/foo bar"),
            (
                "./.config/ghostty: Needs upstream (main)",
                "./.config/ghostty",
            ),
            ("./Downloads: Operation not permitted", "./Downloads"),
        ] {
            assert_eq!(first(input).as_deref(), Some(expected), "{input}");
        }
    }

    #[test]
    fn ghostty_non_matches() {
        for input in [
            "input/output",
            "foo/bar",
            "$10/bar",
            "$10/$20",
            "$10/bar.txt",
            "foo/bar,baz.txt",
            "foo$BAR/baz.txt",
            "foo~/bar.txt",
            "// foo bar",
            "//foo",
        ] {
            assert_eq!(first(input), None, "{input}");
        }
    }

    #[test]
    fn windows_paths() {
        for (input, expected) in [
            ("error at C:\\foo\\bar.rs:12:5 here", "C:\\foo\\bar.rs:12:5"),
            ("C:/Users/me/notes.txt", "C:/Users/me/notes.txt"),
            ("src\\main.rs:10", "src\\main.rs:10"),
            ("open .\\build\\out.log now", ".\\build\\out.log"),
            ("..\\README.md", "..\\README.md"),
            ("~\\Desktop\\a.txt", "~\\Desktop\\a.txt"),
            (
                "C:\\Program Files\\Voyager7\\voyager7.exe",
                "C:\\Program Files\\Voyager7\\voyager7.exe",
            ),
            ("  --> src/main.rs:10:5", "src/main.rs:10:5"),
            ("see C:\\v7\\config:3:1 and more", "C:\\v7\\config:3:1"),
            (
                "see C:\\v7\\my folder\\config:3 and",
                "C:\\v7\\my folder\\config:3",
            ),
        ] {
            assert_eq!(first(input).as_deref(), Some(expected), "{input}");
        }
        // A word before the drive letter is not a drive.
        assert_eq!(first("abC:\\x"), None);
    }

    #[test]
    fn the_path_under_the_pointer() {
        let line: Vec<char> = "see src/a.rs and src/b.rs".chars().collect();
        assert_eq!(path_at(&line, 6), Some(4..12));
        assert_eq!(path_at(&line, 14), None);
        assert_eq!(path_at(&line, 18), Some(17..25));
        assert_eq!(path_at(&line, 99), None);
    }

    #[test]
    fn paths_resolve_as_windows_opens_them() {
        let env = |name: &str| (name == "HOME").then(|| String::from("C:\\Users\\me"));
        let resolve = |text| resolve(text, Some("D:\\work\\"), "C:\\Users\\me", env);
        assert_eq!(
            resolve("C:\\foo\\bar.rs:12:5").as_deref(),
            Some("C:\\foo\\bar.rs")
        );
        assert_eq!(resolve("C:/foo/bar.rs").as_deref(), Some("C:\\foo\\bar.rs"));
        assert_eq!(
            resolve("src/main.rs:10").as_deref(),
            Some("D:\\work\\src\\main.rs")
        );
        assert_eq!(resolve("./a.txt").as_deref(), Some("D:\\work\\.\\a.txt"));
        assert_eq!(
            resolve("~/notes.md").as_deref(),
            Some("C:\\Users\\me\\notes.md")
        );
        assert_eq!(
            resolve("$HOME/x.txt").as_deref(),
            Some("C:\\Users\\me\\x.txt")
        );
        assert_eq!(resolve("$NOPE/x.txt"), None);
        assert_eq!(
            resolve("/c/Users/a.txt").as_deref(),
            Some("C:\\Users\\a.txt")
        );
        assert_eq!(resolve("/cygdrive/d/a.txt").as_deref(), Some("D:\\a.txt"));
        assert_eq!(resolve("/tmp/a.txt").as_deref(), Some("D:\\tmp\\a.txt"));
        assert_eq!(super::resolve("src/a.rs", None, "", |_| None), None);
    }

    #[test]
    fn locations_split_off_the_line_and_column() {
        assert_eq!(
            location("src/main.rs:10"),
            ("src/main.rs", Some((10, None)))
        );
        assert_eq!(
            location("src/main.rs:10:5"),
            ("src/main.rs", Some((10, Some(5))))
        );
        assert_eq!(
            location("C:\\foo\\bar.rs:12:5"),
            ("C:\\foo\\bar.rs", Some((12, Some(5))))
        );
        assert_eq!(location("C:\\foo\\bar.rs"), ("C:\\foo\\bar.rs", None));
        assert_eq!(location("src/a:b.rs"), ("src/a:b.rs", None));
        assert_eq!(location("C:12"), ("C:12", None));
    }
}
