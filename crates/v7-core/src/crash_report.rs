//! Local crash reports (ADR 0010, `+crash-report`): what the crash handler
//! names its files and how the CLI lists them. Reports stay on this computer;
//! nothing is ever sent anywhere.
//!
//! A report is `%LOCALAPPDATA%\Voyager7\crash\<id>.txt` (what happened, a
//! backtrace and the `+version --full` summary) and `<id>.dmp` (a minidump).
//! The id is the local time and process: `YYYYMMDD-HHMMSS-PID`, so ids sort
//! by time.
extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::fmt::Write;

/// The folder under `%LOCALAPPDATA%\Voyager7`.
pub const DIRECTORY: &str = "crash";
/// Reports kept; writing a new one removes the oldest beyond this.
pub const KEEP: usize = 10;
/// The longest id: 8 + 1 + 6 + 1 + 10 digits of a `u32` process id.
pub const ID_LENGTH_MAX: usize = 26;
/// The exception code a Rust panic is recorded with in the minidump, so a
/// debugger shows it as the crash ('V7P' in the customer range).
pub const PANIC_CODE: u32 = 0xE056_3750;

/// Write the id for local `[year, month, day, hour, minute, second]` and a
/// process id. Allocation-free: the crash handler calls it.
/// # Errors
/// Only the writer's.
pub fn write_id(out: &mut impl Write, time: [u16; 6], process: u32) -> core::fmt::Result {
    let [year, month, day, hour, minute, second] = time;
    write!(
        out,
        "{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}-{process}"
    )
}

/// Whether `name` (a file name without its extension) is a report id.
#[must_use]
pub fn is_id(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() < 17 || bytes.len() > ID_LENGTH_MAX {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| match index {
        8 | 15 => *byte == b'-',
        _ => byte.is_ascii_digit(),
    })
}

/// The id of a report file (`<id>.txt` or `<id>.dmp`), or None.
#[must_use]
pub fn file_id(file: &str) -> Option<&str> {
    let (id, extension) = file.rsplit_once('.')?;
    (is_id(id) && (extension.eq_ignore_ascii_case("txt") || extension.eq_ignore_ascii_case("dmp")))
        .then_some(id)
}

/// A short name for common exception codes.
#[must_use]
pub fn exception_name(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "access violation",
        0xC000_0006 => "in-page error",
        0xC000_001D => "illegal instruction",
        0xC000_0025 => "noncontinuable exception",
        0xC000_008C => "array bounds exceeded",
        0xC000_0094 => "integer divide by zero",
        0xC000_0095 => "integer overflow",
        0xC000_0096 => "privileged instruction",
        0xC000_00FD => "stack overflow",
        0xC000_0374 => "heap corruption",
        0xC000_0409 => "stack buffer overrun",
        0x8000_0003 => "breakpoint",
        PANIC_CODE => "Rust panic",
        _ => "exception",
    }
}

/// The access an access violation's first parameter names.
#[must_use]
pub fn access_name(kind: usize) -> &'static str {
    match kind {
        0 => "reading",
        1 => "writing",
        8 => "executing",
        _ => "accessing",
    }
}

/// Write `path` with a `\Users\<name>` folder masked as `%USERNAME%`, as
/// `+version --full` prints paths. Allocation-free.
/// # Errors
/// Only the writer's.
pub fn write_masked(out: &mut impl Write, path: &str) -> core::fmt::Result {
    const USERS: &str = "\\users\\";
    let mut start = None;
    for (index, _) in path.char_indices() {
        if path
            .get(index..index + USERS.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(USERS))
        {
            start = Some(index + USERS.len());
            break;
        }
    }
    let Some(start) = start.filter(|s| path.get(*s..).is_some_and(|r| !r.is_empty())) else {
        return out.write_str(path);
    };
    let rest = path.get(start..).unwrap_or_default();
    let end = rest.find('\\').map_or(path.len(), |i| start + i);
    out.write_str(path.get(..start).unwrap_or_default())?;
    out.write_str("%USERNAME%")?;
    out.write_str(path.get(end..).unwrap_or_default())
}

/// One report as `+crash-report` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// Local `[year, month, day, hour, minute, second]` it was written.
    pub written: [u16; 6],
    /// Seconds since then; None if the clock says it is in the future.
    pub age_seconds: Option<u64>,
}

/// `+crash-report`'s output: newest first, one line each as Ghostty prints
/// them (`<name> (<age> ago)`), with the local date added.
#[must_use]
pub fn list(mut entries: Vec<Entry>) -> String {
    // Newest first, as Ghostty sorts by modification time.
    sort(&mut entries, |a, b| (b.written, &b.id) < (a.written, &a.id));
    entries.dedup_by(|a, b| a.id == b.id);
    let mut text = String::new();
    for entry in entries {
        let [year, month, day, hour, minute, second] = entry.written;
        let _ = write!(
            text,
            "{} ({year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}, ",
            entry.id
        );
        match entry.age_seconds {
            Some(seconds) if seconds > 0 => {
                text.push_str(&crate::command_finish::duration(
                    seconds.saturating_mul(1000),
                ));
                text.push_str(" ago)\n");
            }
            _ => text.push_str("now)\n"),
        }
    }
    text
}

/// A stable insertion sort for the short lists here: core's sorts add
/// several KB of code per use, and the executable has a size budget.
pub fn sort<T>(items: &mut [T], less: impl Fn(&T, &T) -> bool) {
    for end in 1..items.len() {
        let mut index = end;
        while index > 0
            && let (Some(previous), Some(item)) = (items.get(index - 1), items.get(index))
            && less(item, previous)
        {
            items.swap(index - 1, index);
            index -= 1;
        }
    }
}

/// Ghostty's message for an empty list, shown only on a console.
pub const NONE: &str = "No crash reports! \u{1f47b}\n";

/// A report id in a fixed buffer, for the crash handler's pruning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Id {
    length: u8,
    bytes: [u8; ID_LENGTH_MAX],
}
impl Id {
    pub const EMPTY: Self = Self {
        length: 0,
        bytes: [0; ID_LENGTH_MAX],
    };
    /// The id of a report file name, or None.
    #[must_use]
    pub fn of_file(file: &str) -> Option<Self> {
        let id = file_id(file)?;
        let mut result = Self::EMPTY;
        result
            .bytes
            .get_mut(..id.len())?
            .copy_from_slice(id.as_bytes());
        result.length = u8::try_from(id.len()).ok()?;
        Some(result)
    }
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.bytes
            .get(..usize::from(self.length))
            .and_then(|b| core::str::from_utf8(b).ok())
            .unwrap_or_default()
    }
}

/// Sort and deduplicate `ids` in place; the leading part returned is what
/// to remove so the newest `keep` remain. Allocation-free.
pub fn prune(ids: &mut [Id], keep: usize) -> &[Id] {
    sort(ids, |a, b| a.as_str() < b.as_str());
    let mut unique = 0;
    for index in 0..ids.len() {
        let Some(id) = ids.get(index).copied() else {
            break;
        };
        if unique == 0 || ids.get(unique - 1).is_some_and(|last| *last != id) {
            if let Some(slot) = ids.get_mut(unique) {
                *slot = id;
            }
            unique += 1;
        }
    }
    let excess = unique.saturating_sub(keep);
    ids.get(..excess).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{string::ToString, vec};

    #[test]
    fn ids_sort_by_time_and_round_trip() {
        let mut id = String::new();
        write_id(&mut id, [2026, 11, 29, 9, 3, 7], 4242).unwrap();
        assert_eq!(id, "20261129-090307-4242");
        assert!(is_id(&id));
        assert_eq!(file_id("20261129-090307-4242.txt"), Some(id.as_str()));
        assert_eq!(file_id("20261129-090307-4242.DMP"), Some(id.as_str()));
        let mut max = String::new();
        write_id(&mut max, [9999, 12, 31, 23, 59, 59], u32::MAX).unwrap();
        assert_eq!(max.len(), ID_LENGTH_MAX);
        assert!(is_id(&max));
    }

    #[test]
    fn other_files_are_not_reports() {
        for name in [
            "voyager7.log",
            "20261129-090307-.txt",
            "20261129-090307-4242.log",
            "2026112-090307-4242.txt",
            "20261129_090307-4242.txt",
            "20261129-090307-42a2.txt",
            "x20261129-090307-4242.txt",
        ] {
            assert_eq!(file_id(name), None, "{name}");
        }
    }

    #[test]
    fn lists_newest_first_with_ages() {
        let entry = |id: &str, written, age| Entry {
            id: id.to_string(),
            written,
            age_seconds: age,
        };
        let text = list(vec![
            entry("20261128-100000-1", [2026, 11, 28, 10, 0, 0], Some(90_061)),
            entry("20261129-090307-4242", [2026, 11, 29, 9, 3, 7], Some(303)),
            entry("20261129-090307-4242", [2026, 11, 29, 9, 3, 7], Some(303)),
            entry("20261129-100000-7", [2026, 11, 29, 10, 0, 0], None),
        ]);
        assert_eq!(
            text,
            "20261129-100000-7 (2026-11-29 10:00:00, now)\n\
             20261129-090307-4242 (2026-11-29 09:03:07, 5m 3s ago)\n\
             20261128-100000-1 (2026-11-28 10:00:00, 1d 1h 1m 1s ago)\n"
        );
        assert_eq!(list(Vec::new()), "");
    }

    #[test]
    fn prunes_the_oldest_beyond_the_limit() {
        let files = [
            "20261129-000003-1.txt",
            "20261129-000001-1.txt",
            "20261129-000001-1.dmp",
            "20261129-000002-1.dmp",
        ];
        let mut ids = files.map(|f| Id::of_file(f).unwrap());
        let removed: Vec<&str> = prune(&mut ids, 2).iter().map(Id::as_str).collect();
        assert_eq!(removed, ["20261129-000001-1"]);
        let mut ids = files.map(|f| Id::of_file(f).unwrap());
        assert!(prune(&mut ids, 3).is_empty());
        let mut ids = files.map(|f| Id::of_file(f).unwrap());
        assert_eq!(prune(&mut ids, 0).len(), 3);
        assert!(prune(&mut [], 1).is_empty());
        assert!(Id::of_file("voyager7.log").is_none());
    }

    #[test]
    fn sorts_stably() {
        let mut items = [(3, 'a'), (1, 'b'), (3, 'c'), (2, 'd'), (1, 'e')];
        sort(&mut items, |a, b| a.0 < b.0);
        assert_eq!(items, [(1, 'b'), (1, 'e'), (2, 'd'), (3, 'a'), (3, 'c')]);
        sort(&mut [0_u8; 0], |a, b| a < b);
    }

    #[test]
    fn masks_the_user_folder() {
        let mut text = String::new();
        write_masked(&mut text, "C:\\Users\\sal\\AppData\\Local\\x.exe").unwrap();
        assert_eq!(text, "C:\\Users\\%USERNAME%\\AppData\\Local\\x.exe");
        text.clear();
        write_masked(&mut text, "C:\\Program Files\\Voyager7\\voyager7.exe").unwrap();
        assert_eq!(text, "C:\\Program Files\\Voyager7\\voyager7.exe");
        text.clear();
        write_masked(&mut text, "C:\\USERS\\me").unwrap();
        assert_eq!(text, "C:\\USERS\\%USERNAME%");
    }

    #[test]
    fn names_exceptions() {
        assert_eq!(exception_name(0xC000_0005), "access violation");
        assert_eq!(exception_name(PANIC_CODE), "Rust panic");
        assert_eq!(exception_name(1), "exception");
        assert_eq!(access_name(1), "writing");
    }
}
