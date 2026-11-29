//! `+ssh-cache`: the hosts `+ssh` has installed its terminfo entry on, in
//! Ghostty's file format and with its rules (pinned `src/cli/ssh_cache.zig`,
//! `src/cli/ssh-cache/DiskCache.zig` and `Entry.zig`). Each line is
//! `destination|unix seconds|terminfo version`; a destination is
//! `[user@]host[:port]`, with `[ipv6]:port` brackets. File access goes through
//! [`Store`] so the rules run, and are tested, without Windows.
extern crate alloc;
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

/// Ghostty reads at most this much of the file (`MAX_CACHE_SIZE`); a larger
/// one is an error rather than a partial list.
pub const MAX_CACHE_SIZE: usize = 512 * 1024;
/// The version an entry without one means (`Entry.parse`).
const DEFAULT_VERSION: &str = "xterm-ghostty";
/// The last second of 9999-12-31, so a timestamp always prints four year digits.
const LAST_SECOND: i64 = 253_402_300_799;

/// One cached destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub hostname: String,
    pub timestamp: i64,
    pub terminfo_version: String,
}

impl Entry {
    /// Ghostty's `Entry.parse`: empty `|` fields are skipped, a missing
    /// version is `xterm-ghostty`, and a bad timestamp drops the line.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let trimmed = line.trim_matches([' ', '\t', '\r', '\n']);
        let mut fields = trimmed.split('|').filter(|field| !field.is_empty());
        let hostname = fields.next()?;
        let timestamp = fields.next()?.parse().ok()?;
        let terminfo_version = fields.next().unwrap_or(DEFAULT_VERSION);
        Some(Self {
            hostname: hostname.into(),
            timestamp,
            terminfo_version: terminfo_version.into(),
        })
    }
    /// The file line, with its newline.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}|{}|{}\n",
            self.hostname, self.timestamp, self.terminfo_version
        )
    }
}

/// Ghostty's `readEntries`: a destination listed twice keeps its newest line.
#[must_use]
pub fn parse_entries(content: &str) -> BTreeMap<String, Entry> {
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    for line in content.split('\n') {
        let Some(entry) = Entry::parse(line) else {
            continue;
        };
        match entries.get_mut(&entry.hostname) {
            Some(existing) => {
                if entry.timestamp > existing.timestamp {
                    *existing = entry;
                }
            }
            None => {
                entries.insert(entry.hostname.clone(), entry);
            }
        }
    }
    entries
}

/// The file's content for `entries`, sorted by destination.
#[must_use]
pub fn serialize(entries: &BTreeMap<String, Entry>) -> String {
    entries.values().map(Entry::line).collect()
}

/// `[user@]host[:port]`, as Ghostty's `isValidCacheKey`.
#[must_use]
pub fn is_valid_key(key: &str) -> bool {
    match key.split_once('@') {
        Some((user, host)) => valid_user(user) && valid_host_port(host),
        None => !key.is_empty() && valid_host_port(key),
    }
}

/// A destination's host and optional port: `[host]:port`, or `host:port`
/// when the text has exactly one colon. Anything else is all host.
#[must_use]
pub fn split_host_port(text: &str) -> (&str, Option<&str>) {
    if let Some(rest) = text.strip_prefix('[') {
        return match rest.split_once("]:") {
            Some((host, port)) => (host, Some(port)),
            None => (text, None),
        };
    }
    match text.split_once(':') {
        Some((host, port)) if !port.contains(':') => (host, Some(port)),
        _ => (text, None),
    }
}

fn valid_host_port(text: &str) -> bool {
    let (host, port) = split_host_port(text);
    let Some(port) = port else {
        return valid_host(host);
    };
    // Only an IPv6 address is bracketed, and it must be when it has a port.
    let bracketed = text.starts_with('[');
    let ip6 = host.contains(':');
    bracketed == ip6 && valid_host(host) && valid_port(port)
}

fn valid_port(port: &str) -> bool {
    !port.starts_with('0')
        && port.bytes().all(|c| c.is_ascii_digit())
        && port.parse::<u16>().is_ok()
}

/// Zig's `HostName.validate` (labels of letters, digits and inner hyphens, a
/// trailing dot allowed) or an IPv6 address without a scope.
fn valid_host(host: &str) -> bool {
    valid_hostname(host) || host.parse::<core::net::Ipv6Addr>().is_ok()
}

fn valid_hostname(host: &str) -> bool {
    let name = host.strip_suffix('.').unwrap_or(host);
    if name.is_empty() || name.len() > 253 {
        return false;
    }
    name.split('.').all(|label| {
        let bytes = label.as_bytes();
        let edges = bytes
            .first()
            .zip(bytes.last())
            .is_some_and(|(a, b)| a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric());
        bytes.len() <= 63
            && edges
            && bytes
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'-')
    })
}

fn valid_user(user: &str) -> bool {
    (1..=64).contains(&user.len())
        && user
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

/// Ghostty's `matchesQuery`: `user@host` matches one destination, a bare
/// `host` every user and port on it, `host:port` every user on that port.
/// No port is port 22.
#[must_use]
pub fn matches_query(key: &str, query: &str) -> bool {
    let (key_user, key_rest) = key
        .split_once('@')
        .map_or((None, key), |(u, r)| (Some(u), r));
    let (query_user, query_rest) = query
        .split_once('@')
        .map_or((None, query), |(u, r)| (Some(u), r));
    if let Some(user) = query_user
        && key_user != Some(user)
    {
        return false;
    }
    let (key_host, key_port) = split_host_port(key_rest);
    let (query_host, query_port) = split_host_port(query_rest);
    if key_host != query_host {
        return false;
    }
    if query_user.is_none() && query_port.is_none() {
        return true;
    }
    key_port.unwrap_or("22") == query_port.unwrap_or("22")
}

/// `YYYY-MM-DDTHH:MM:SSZ`, clamped to years 1970 through 9999.
#[must_use]
pub fn format_timestamp(timestamp: i64) -> String {
    let seconds = timestamp.clamp(0, LAST_SECOND);
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // Howard Hinnant's civil_from_days, for days since 1970-01-01.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

/// The age in its largest whole unit (`2w ago`), or `now` for none.
#[must_use]
pub fn relative_age(now: i64, timestamp: i64) -> String {
    const UNITS: [(u64, &str); 6] = [
        (365 * 86_400, "y"),
        (7 * 86_400, "w"),
        (86_400, "d"),
        (3600, "h"),
        (60, "m"),
        (1, "s"),
    ];
    let age = u64::try_from(now.saturating_sub(timestamp)).unwrap_or(0);
    if age == 0 {
        return "now".into();
    }
    // Ghostty caps the age where its nanosecond Duration would overflow.
    let age = age.min(u64::MAX / 1_000_000_000);
    let (unit, name) = UNITS
        .iter()
        .copied()
        .find(|(unit, _)| age >= *unit)
        .unwrap_or((1, "s"));
    format!("{}{name} ago", age / unit)
}

/// The listing: destinations sorted, timestamps in one column.
#[must_use]
pub fn listing<'a>(entries: impl IntoIterator<Item = &'a Entry>, now: i64) -> String {
    let mut items: Vec<&Entry> = entries.into_iter().collect();
    items.sort_by(|a, b| a.hostname.cmp(&b.hostname));
    let widest = items.iter().map(|e| e.hostname.len()).max().unwrap_or(0);
    let mut text = String::new();
    for entry in items {
        let _ = writeln!(
            text,
            "{:<width$}{} ({})",
            entry.hostname,
            format_timestamp(entry.timestamp),
            relative_age(now, entry.timestamp),
            width = widest + 2
        );
    }
    text
}

/// A cache operation's failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The destination is not `[user@]host[:port]`.
    InvalidCacheKey,
    /// The file could not be used; the name follows Zig's error names
    /// (`FileNotFound`, `AccessDenied`, ...), as Ghostty prints them.
    Io(String),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidCacheKey => f.write_str("InvalidCacheKey"),
            Self::Io(name) => f.write_str(name),
        }
    }
}

impl Error {
    /// Whether to warn about it (`DiskCache.isFailure`): a destination that
    /// cannot be a key only skips the cache.
    #[must_use]
    pub const fn is_failure(&self) -> bool {
        matches!(self, Self::Io(_))
    }
}

/// The cache file.
pub trait Store {
    /// The path, for messages.
    fn path(&self) -> &str;
    /// The file's bytes, or `None` when it does not exist.
    /// # Errors
    /// Returns the failure's Zig-style name.
    fn read(&mut self) -> Result<Option<Vec<u8>>, String>;
    /// Create the folder if needed and replace the file atomically.
    /// # Errors
    /// Returns the failure's Zig-style name.
    fn write(&mut self, bytes: &[u8]) -> Result<(), String>;
    /// Delete the file; a missing file is not an error.
    /// # Errors
    /// Returns the failure's Zig-style name.
    fn delete(&mut self) -> Result<(), String>;
}

fn load(store: &mut dyn Store) -> Result<Option<BTreeMap<String, Entry>>, Error> {
    let Some(bytes) = store.read().map_err(Error::Io)? else {
        return Ok(None);
    };
    if bytes.len() > MAX_CACHE_SIZE {
        return Err(Error::Io("StreamTooLong".into()));
    }
    Ok(Some(parse_entries(&String::from_utf8_lossy(&bytes))))
}

fn save(store: &mut dyn Store, entries: &BTreeMap<String, Entry>) -> Result<(), Error> {
    store
        .write(serialize(entries).as_bytes())
        .map_err(Error::Io)
}

/// Every cached destination.
/// # Errors
/// Returns a file failure.
pub fn list(store: &mut dyn Store) -> Result<BTreeMap<String, Entry>, Error> {
    Ok(load(store)?.unwrap_or_default())
}

/// Record `key` at `timestamp` with `version`, replacing an older record.
/// # Errors
/// Returns an invalid key or a file failure.
pub fn add(store: &mut dyn Store, key: &str, version: &str, timestamp: i64) -> Result<(), Error> {
    if !is_valid_key(key) {
        return Err(Error::InvalidCacheKey);
    }
    let mut entries = load(store)?.unwrap_or_default();
    entries.insert(
        key.into(),
        Entry {
            hostname: key.into(),
            timestamp,
            terminfo_version: version.into(),
        },
    );
    save(store, &entries)
}

/// Forget `key`; returns whether it was there.
/// # Errors
/// Returns an invalid key or a file failure.
pub fn remove(store: &mut dyn Store, key: &str) -> Result<bool, Error> {
    if !is_valid_key(key) {
        return Err(Error::InvalidCacheKey);
    }
    let Some(mut entries) = load(store)? else {
        return Ok(false);
    };
    let removed = entries.remove(key).is_some();
    save(store, &entries)?;
    Ok(removed)
}

/// Forget every destination older than `max_age` seconds; returns how many.
/// # Errors
/// Returns a file failure.
pub fn prune(store: &mut dyn Store, max_age: u64, now: i64) -> Result<usize, Error> {
    let Some(mut entries) = load(store)? else {
        return Ok(0);
    };
    let before = entries.len();
    entries.retain(|_, entry| {
        u64::try_from(now.saturating_sub(entry.timestamp)).unwrap_or(0) <= max_age
    });
    let pruned = before - entries.len();
    save(store, &entries)?;
    Ok(pruned)
}

/// Whether `key` is cached with this terminfo `version`.
/// # Errors
/// Returns an invalid key or a file failure.
pub fn contains(store: &mut dyn Store, key: &str, version: &str) -> Result<bool, Error> {
    if !is_valid_key(key) {
        return Err(Error::InvalidCacheKey);
    }
    Ok(load(store)?
        .and_then(|mut entries| entries.remove(key))
        .is_some_and(|entry| entry.terminfo_version == version))
}

/// What one `+ssh-cache` command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Request {
    clear: bool,
    add: Option<String>,
    remove: Option<String>,
    prune: Option<u64>,
    query: Option<String>,
}

/// How `+ssh-cache` ends.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The process exit status.
    Exit(u32),
    /// `--help` or `-h`: print the action's help, status 0.
    Help,
}

/// Text for the two standard streams, written in order by the caller.
#[derive(Debug, Default)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

/// Run `+ssh-cache` with the arguments after the program name.
pub fn run(
    args: &[String],
    store: &mut dyn Store,
    version: &str,
    now: i64,
    out: &mut Output,
) -> Outcome {
    match parse(args, out) {
        Ok(request) => Outcome::Exit(execute(&request, store, version, now, out)),
        Err(outcome) => outcome,
    }
}

const INVALID: &str = "' (expected [user@]hostname[:port])\n";

fn parse(args: &[String], out: &mut Output) -> Result<Request, Outcome> {
    let mut request = Request::default();
    let mut flags = Vec::new();
    // Ghostty skips every `+word` argument, the action among them.
    for arg in args.iter().filter(|a| !a.starts_with('+')) {
        let host = arg.strip_prefix("--host=");
        if let Some(host) = host {
            let _ = writeln!(
                out.stderr,
                "Warning: --host is deprecated; pass the destination directly, e.g. `voyager7 +ssh-cache {host}`."
            );
        }
        let destination = host.or_else(|| (!arg.starts_with('-')).then_some(arg.as_str()));
        match destination {
            Some(_) if request.query.is_some() => {
                out.stderr
                    .push_str("Error: only one destination may be specified.\n");
                return Err(Outcome::Exit(2));
            }
            Some(destination) => request.query = Some(destination.into()),
            None => flags.push(arg.as_str()),
        }
    }
    for flag in flags {
        if flag == "--help" || flag == "-h" {
            return Err(Outcome::Help);
        }
        let Some(name) = flag.strip_prefix("--") else {
            return Err(unknown(out));
        };
        let (key, value) = name
            .split_once('=')
            .map_or((name, None), |(k, v)| (k, Some(v)));
        let valid = match key {
            "clear" => match value.map_or(Some(true), crate::ssh::parse_bool) {
                Some(on) => {
                    request.clear = on;
                    true
                }
                None => false,
            },
            "add" | "remove" => match value {
                Some(text) => {
                    let slot = if key == "add" {
                        &mut request.add
                    } else {
                        &mut request.remove
                    };
                    *slot = Some(text.into());
                    true
                }
                None => false,
            },
            "prune" => match value
                .filter(|text| !text.is_empty())
                .and_then(crate::resize_overlay::duration_ms)
            {
                Some(ms) => {
                    request.prune = Some(ms / 1000);
                    true
                }
                None => false,
            },
            _ => return Err(unknown(out)),
        };
        if !valid {
            out.stderr.push_str("Error: invalid flag value.\n");
            return Err(Outcome::Exit(2));
        }
    }
    Ok(request)
}

fn unknown(out: &mut Output) -> Outcome {
    out.stderr.push_str("Error: unknown flag.\n");
    Outcome::Exit(2)
}

fn execute(
    request: &Request,
    store: &mut dyn Store,
    version: &str,
    now: i64,
    out: &mut Output,
) -> u32 {
    let actions = usize::from(request.clear)
        + usize::from(request.add.is_some())
        + usize::from(request.remove.is_some())
        + usize::from(request.prune.is_some())
        + usize::from(request.query.is_some());
    if actions > 1 {
        out.stderr.push_str(
            "Error: only one of a destination, --clear, --add, --remove, or --prune may be specified.\n",
        );
        return 2;
    }
    let path = store.path().to_string();
    if request.clear {
        return match store.delete() {
            Ok(()) => 0,
            Err(e) => fail(
                out,
                &format!("Error: unable to clear cache '{path}': {e}\n"),
                1,
            ),
        };
    }
    if let Some(key) = &request.add {
        return match add(store, key, version, now) {
            Ok(()) => 0,
            Err(Error::InvalidCacheKey) => fail(
                out,
                &format!("Error: invalid destination '{key}{INVALID}"),
                2,
            ),
            Err(e) => fail(
                out,
                &format!("Error: unable to add '{key}' to cache '{path}': {e}\n"),
                1,
            ),
        };
    }
    if let Some(key) = &request.remove {
        return match remove(store, key) {
            Ok(true) => 0,
            Ok(false) => fail(out, &format!("Error: '{key}' is not in the cache.\n"), 1),
            Err(Error::InvalidCacheKey) => fail(
                out,
                &format!("Error: invalid destination '{key}{INVALID}"),
                2,
            ),
            Err(e) => fail(
                out,
                &format!("Error: unable to remove '{key}' from cache '{path}': {e}\n"),
                1,
            ),
        };
    }
    if let Some(max_age) = request.prune {
        if max_age == 0 {
            return fail(
                out,
                "Error: --prune requires a duration of at least one second.\n",
                2,
            );
        }
        return match prune(store, max_age, now) {
            Ok(count) => {
                let _ = writeln!(out.stdout, "Pruned cache entries: {count}");
                0
            }
            Err(e) => fail(
                out,
                &format!("Error: unable to prune cache '{path}': {e}\n"),
                1,
            ),
        };
    }
    show(request.query.as_deref(), store, now, out)
}

fn show(query: Option<&str>, store: &mut dyn Store, now: i64, out: &mut Output) -> u32 {
    let entries = match list(store) {
        Ok(entries) => entries,
        Err(e) => {
            let path = store.path().to_string();
            return fail(
                out,
                &format!("Error: unable to read cache '{path}': {e}\n"),
                1,
            );
        }
    };
    let Some(query) = query else {
        out.stdout.push_str(&listing(entries.values(), now));
        return 0;
    };
    if !is_valid_key(query) {
        return fail(
            out,
            &format!("Error: invalid destination '{query}{INVALID}"),
            2,
        );
    }
    let matches: Vec<&Entry> = entries
        .values()
        .filter(|entry| matches_query(&entry.hostname, query))
        .collect();
    if matches.is_empty() {
        return 1;
    }
    out.stdout.push_str(&listing(matches, now));
    0
}

fn fail(out: &mut Output, message: &str, code: u32) -> u32 {
    out.stderr.push_str(message);
    code
}
