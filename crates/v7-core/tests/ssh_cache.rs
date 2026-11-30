//! `+ssh-cache`, against pinned Ghostty's own test cases where it has them.
use v7_core::ssh_cache::{
    self, Entry, Outcome, Output, Store, format_timestamp, is_valid_key, listing, matches_query,
    parse_entries, relative_age, split_host_port,
};

/// An in-memory cache file.
#[derive(Default)]
struct Memory {
    file: Option<Vec<u8>>,
    broken: bool,
    writes: usize,
}

impl Store for Memory {
    fn path(&self) -> &'static str {
        r"C:\Users\me\AppData\Local\Voyager7\ssh_cache"
    }
    fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        if self.broken {
            return Err("AccessDenied".into());
        }
        Ok(self.file.clone())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.broken {
            return Err("AccessDenied".into());
        }
        self.writes += 1;
        self.file = Some(bytes.to_vec());
        Ok(())
    }
    fn delete(&mut self) -> Result<(), String> {
        if self.broken {
            return Err("AccessDenied".into());
        }
        self.file = None;
        Ok(())
    }
}

fn text(store: &Memory) -> String {
    String::from_utf8_lossy(&store.file.clone().unwrap_or_default()).into_owned()
}

fn cli(store: &mut Memory, line: &str, now: i64) -> (Outcome, Output) {
    let args: Vec<String> = line.split_whitespace().map(String::from).collect();
    let mut out = Output::default();
    let outcome = ssh_cache::run(&args, store, "v2", now, &mut out);
    (outcome, out)
}

#[test]
fn entries_parse_as_ghostty_parses_them() {
    let entry = Entry::parse("example.com|1640995200|xterm-ghostty").unwrap();
    assert_eq!(entry.hostname, "example.com");
    assert_eq!(entry.timestamp, 1_640_995_200);
    assert_eq!(entry.terminfo_version, "xterm-ghostty");
    assert_eq!(
        Entry::parse("test.com|1640995200")
            .unwrap()
            .terminfo_version,
        "xterm-ghostty"
    );
    assert_eq!(
        Entry::parse("user@server.example.com|1640995200|x")
            .unwrap()
            .hostname,
        "user@server.example.com"
    );
    for bad in [
        "",
        "v1",
        "example.com",
        "example.com|invalid",
        "\n",
        "   \t  \n",
    ] {
        assert!(Entry::parse(bad).is_none(), "{bad:?}");
    }
    assert!(Entry::parse("example.com|1640995200|").is_some());
    assert!(Entry::parse("host|123|term|extra").is_some());
    assert!(Entry::parse("  host|123|term  ").is_some());
    assert!(Entry::parse("host|999999999999999999999999999999999999|xterm-ghostty").is_none());
    assert_eq!(Entry::parse("h|5|v").unwrap().line(), "h|5|v\n");
}

#[test]
fn a_destination_listed_twice_keeps_its_newest_line_and_garbage_is_dropped() {
    let entries = parse_entries("HELLO!\na|10|old\r\nb|3|x\na|20|new\na|15|mid\n\n");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries["a"].timestamp, 20);
    assert_eq!(entries["a"].terminfo_version, "new");
    assert_eq!(ssh_cache::serialize(&entries), "a|20|new\nb|3|x\n");
}

#[test]
fn keys_are_user_at_host_with_an_optional_port() {
    for good in [
        "example.com",
        "user@example.com",
        "user@example.com:2222",
        "user@[2001:db8::1]:2222",
        "user@::1",
        "192.168.122.1",
        "sal@192.168.122.1:2242",
        "a_b-c.d@host.",
        "example.com:65535",
    ] {
        assert!(is_valid_key(good), "{good}");
    }
    for bad in [
        "",
        "@example.com",
        "us er@example.com",
        r"dom\user@example.com",
        "user@",
        "user@-bad.com",
        "user@bad-.com",
        "user@a..b",
        "example.com:0",
        "example.com:022",
        "example.com:65536",
        "example.com:",
        "[example.com]:22",
        "user@2001:db8::1:22x",
        "fe80::1%eth0",
        &"a".repeat(65),
    ] {
        let key = if bad.len() == 65 {
            format!("{bad}@host")
        } else {
            bad.to_string()
        };
        assert!(!is_valid_key(&key), "{key}");
    }
    assert!(!is_valid_key(&format!("{}.com", "a".repeat(64))));
    assert_eq!(split_host_port("[::1]:2222"), ("::1", Some("2222")));
    assert_eq!(split_host_port("::1"), ("::1", None));
    assert_eq!(split_host_port("host:22"), ("host", Some("22")));
}

#[test]
fn queries_match_as_ghostty_matches_them() {
    assert!(matches_query("user@example.com", "user@example.com"));
    assert!(!matches_query("root@example.com", "user@example.com"));
    assert!(!matches_query("example.com", "user@example.com"));
    assert!(matches_query("user@example.com", "example.com"));
    assert!(matches_query("example.com", "example.com"));
    assert!(!matches_query("user@other.com", "example.com"));
    assert!(matches_query("user@example.com:2222", "example.com"));
    assert!(matches_query("user@[::1]:2222", "::1"));
    assert!(matches_query("user@::1", "::1"));
    assert!(matches_query("root@example.com:2222", "example.com:2222"));
    assert!(!matches_query("user@example.com", "example.com:2222"));
    assert!(!matches_query("user@example.com:2223", "example.com:2222"));
    assert!(matches_query("user@[::1]:2222", "[::1]:2222"));
    assert!(!matches_query("user@example.com:2222", "user@example.com"));
    assert!(matches_query("user@example.com", "example.com:22"));
    assert!(matches_query("user@example.com:22", "user@example.com"));
    assert!(matches_query("user@[::1]:22", "user@::1"));
    assert!(!matches_query("user@example.com:2222", "example.com:22"));
}

#[test]
fn timestamps_and_ages_print_as_ghostty_prints_them() {
    assert_eq!(format_timestamp(1_778_021_373), "2026-05-05T22:49:33Z");
    assert_eq!(format_timestamp(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_timestamp(-5), "1970-01-01T00:00:00Z");
    assert_eq!(format_timestamp(i64::MAX), "9999-12-31T23:59:59Z");
    assert_eq!(format_timestamp(951_782_400), "2000-02-29T00:00:00Z");
    let now = 2_000_000_000;
    assert_eq!(relative_age(now, i64::MAX), "now");
    assert_eq!(relative_age(now, -100), "63y ago");
    assert!(relative_age(i64::MAX, 0).ends_with(" ago"));
    assert_eq!(relative_age(now, now + 100), "now");
    assert_eq!(relative_age(now, now), "now");
    assert_eq!(relative_age(now, now - 30), "30s ago");
    assert_eq!(relative_age(now, now - 90), "1m ago");
    assert_eq!(relative_age(now, now - 5400), "1h ago");
    assert_eq!(relative_age(now, now - 86_400), "1d ago");
    assert_eq!(relative_age(now, now - 19 * 86_400), "2w ago");
}

#[test]
fn the_listing_sorts_and_aligns_destinations() {
    let entries = parse_entries("zed|100|v\nab|40|v\n");
    assert_eq!(
        listing(entries.values(), 160),
        "ab   1970-01-01T00:00:40Z (2m ago)\nzed  1970-01-01T00:01:40Z (1m ago)\n"
    );
    assert_eq!(listing(parse_entries("").values(), 0), "");
}

#[test]
fn add_remove_and_contains_round_trip_through_the_file() {
    let mut store = Memory {
        file: Some(b"HELLO!".to_vec()),
        ..Memory::default()
    };
    ssh_cache::add(&mut store, "example.com", "v1", 1).unwrap();
    assert!(!ssh_cache::contains(&mut store, "example.com", "v2").unwrap());
    ssh_cache::add(&mut store, "example.com", "v2", 2).unwrap();
    assert!(ssh_cache::contains(&mut store, "example.com", "v2").unwrap());
    assert_eq!(text(&store), "example.com|2|v2\n");
    assert!(ssh_cache::remove(&mut store, "example.com").unwrap());
    assert!(!ssh_cache::remove(&mut store, "example.com").unwrap());
    assert!(!ssh_cache::contains(&mut store, "example.com", "v2").unwrap());
    assert_eq!(
        ssh_cache::add(&mut store, "bad key", "v", 1),
        Err(ssh_cache::Error::InvalidCacheKey)
    );
    let mut empty = Memory::default();
    assert!(!ssh_cache::remove(&mut empty, "a").unwrap());
    assert_eq!(ssh_cache::prune(&mut empty, 5, 0).unwrap(), 0);
    assert_eq!(empty.writes, 0, "nothing to change creates no file");
    let mut huge = Memory {
        file: Some(vec![b'\n'; ssh_cache::MAX_CACHE_SIZE + 1]),
        ..Memory::default()
    };
    assert_eq!(
        ssh_cache::list(&mut huge),
        Err(ssh_cache::Error::Io("StreamTooLong".into()))
    );
}

#[test]
fn the_command_line_lists_queries_and_changes_the_cache() {
    let mut store = Memory::default();
    let (outcome, out) = cli(&mut store, "+ssh-cache", 100);
    assert_eq!((outcome, out.stdout.as_str()), (Outcome::Exit(0), ""));
    assert_eq!(
        cli(&mut store, "--add=sal@host:2242", 100).0,
        Outcome::Exit(0)
    );
    assert_eq!(cli(&mut store, "--add=root@host", 40).0, Outcome::Exit(0));
    assert_eq!(text(&store), "root@host|40|v2\nsal@host:2242|100|v2\n");
    let (outcome, out) = cli(&mut store, "host", 160);
    assert_eq!(outcome, Outcome::Exit(0));
    assert_eq!(
        out.stdout,
        "root@host      1970-01-01T00:00:40Z (2m ago)\nsal@host:2242  1970-01-01T00:01:40Z (1m ago)\n"
    );
    let (outcome, out) = cli(&mut store, "host:2242", 160);
    assert_eq!((outcome, out.stdout.lines().count()), (Outcome::Exit(0), 1));
    let (outcome, out) = cli(&mut store, "nobody@host", 160);
    assert_eq!(
        (outcome, out.stdout.as_str(), out.stderr.as_str()),
        (Outcome::Exit(1), "", "")
    );
    let (outcome, out) = cli(&mut store, "--prune=1m", 160);
    assert_eq!(
        (outcome, out.stdout.as_str()),
        (Outcome::Exit(0), "Pruned cache entries: 1\n")
    );
    let (outcome, out) = cli(&mut store, "--remove=root@host", 160);
    assert_eq!(outcome, Outcome::Exit(1));
    assert_eq!(out.stderr, "Error: 'root@host' is not in the cache.\n");
    assert_eq!(
        cli(&mut store, "--remove=sal@host:2242", 160).0,
        Outcome::Exit(0)
    );
    assert_eq!(cli(&mut store, "--add=a", 1).0, Outcome::Exit(0));
    assert_eq!(cli(&mut store, "--clear", 1).0, Outcome::Exit(0));
    assert_eq!(store.file, None);
    assert_eq!(
        cli(&mut store, "--clear", 1).0,
        Outcome::Exit(0),
        "clearing nothing is fine"
    );
}

#[test]
fn usage_errors_exit_2_with_ghostty_messages() {
    let mut store = Memory::default();
    let cases = [
        (
            "--add=a --remove=b",
            "Error: only one of a destination, --clear, --add, --remove, or --prune may be specified.\n",
        ),
        (
            "--clear host",
            "Error: only one of a destination, --clear, --add, --remove, or --prune may be specified.\n",
        ),
        ("one two", "Error: only one destination may be specified.\n"),
        ("--bogus", "Error: unknown flag.\n"),
        ("-x", "Error: unknown flag.\n"),
        ("--host", "Error: unknown flag.\n"),
        ("--clear=maybe", "Error: invalid flag value.\n"),
        ("--add", "Error: invalid flag value.\n"),
        ("--prune", "Error: invalid flag value.\n"),
        ("--prune=", "Error: invalid flag value.\n"),
        ("--prune=soon", "Error: invalid flag value.\n"),
        (
            "--prune=500ms",
            "Error: --prune requires a duration of at least one second.\n",
        ),
        (
            "--add=-bad",
            "Error: invalid destination '-bad' (expected [user@]hostname[:port])\n",
        ),
        (
            "--remove=a@",
            "Error: invalid destination 'a@' (expected [user@]hostname[:port])\n",
        ),
        (
            "bad_host!",
            "Error: invalid destination 'bad_host!' (expected [user@]hostname[:port])\n",
        ),
    ];
    for (line, message) in cases {
        let (outcome, out) = cli(&mut store, line, 0);
        assert_eq!(outcome, Outcome::Exit(2), "{line}");
        assert_eq!(out.stderr, message, "{line}");
    }
    assert_eq!(store.writes, 0);
    assert_eq!(cli(&mut store, "--help", 0).0, Outcome::Help);
    assert_eq!(cli(&mut store, "host -h", 0).0, Outcome::Help);
    assert_eq!(
        cli(&mut store, "--bogus --help", 0).0,
        Outcome::Exit(2),
        "flags parse in order"
    );
    let (outcome, out) = cli(&mut store, "--host=example.com", 0);
    assert_eq!(outcome, Outcome::Exit(1));
    assert!(out.stderr.starts_with("Warning: --host is deprecated;"));
}

#[test]
fn an_unusable_file_fails_every_operation_with_status_1() {
    let mut store = Memory {
        broken: true,
        ..Memory::default()
    };
    for (line, message) in [
        ("", "Error: unable to read cache '"),
        (
            "--add=example.com",
            "Error: unable to add 'example.com' to cache '",
        ),
        (
            "--remove=example.com",
            "Error: unable to remove 'example.com' from cache '",
        ),
        ("--prune=1s", "Error: unable to prune cache '"),
        ("--clear", "Error: unable to clear cache '"),
    ] {
        let (outcome, out) = cli(&mut store, line, 0);
        assert_eq!(outcome, Outcome::Exit(1), "{line}");
        assert!(out.stderr.starts_with(message), "{line}: {}", out.stderr);
        assert!(out.stderr.ends_with("ssh_cache': AccessDenied\n"), "{line}");
    }
}
