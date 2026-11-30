//! `+ssh`: Ghostty's argument rules and session flow, with a fake machine.
use v7_core::ssh::{
    self, Host, Options, Parsed, TERM_FALLBACK, TERM_GHOSTTY, Terminfo, command_line,
    parse_destination, quote,
};
use v7_core::ssh_cache::{self, Store};

fn args(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

fn options(line: &str) -> Options {
    match ssh::parse(&args(line)) {
        Parsed::Run(options) => options,
        other => unreachable!("{line}: {other:?}"),
    }
}

#[test]
fn our_flags_come_first_and_everything_else_goes_to_ssh_unchanged() {
    let o = options("+ssh --terminfo=false user@example.com");
    assert!(!o.terminfo);
    assert!(o.forward_env);
    assert_eq!(o.ssh_args, ["user@example.com"]);
    assert_eq!(
        options("-p 2222 user@example.com").ssh_args,
        ["-p", "2222", "user@example.com"]
    );
    let o = options("--verbose -- --some-rare-ssh-arg user@example.com");
    assert!(o.verbose);
    assert_eq!(o.ssh_args, ["--some-rare-ssh-arg", "user@example.com"]);
    let o =
        options(r"--ssh=C:\Git\usr\bin\ssh.exe --cache=0 --forward-env=f host --terminfo=false -h");
    assert_eq!(o.ssh, r"C:\Git\usr\bin\ssh.exe");
    assert!(!o.cache);
    assert!(!o.forward_env);
    assert!(o.terminfo, "flags after the destination are ssh's");
    assert_eq!(o.ssh_args, ["host", "--terminfo=false", "-h"]);
    assert_eq!(options("").ssh_args, Vec::<String>::new());
}

#[test]
fn help_and_unknown_flags_follow_ghostty() {
    assert_eq!(ssh::parse(&args("--help host")), Parsed::Help);
    assert_eq!(
        ssh::parse(&args("--verbose -h host")),
        Parsed::Help,
        "ADR 0010"
    );
    assert_eq!(options("-- -h").ssh_args, ["-h"]);
    assert_eq!(
        ssh::parse(&args("--typo --terminfo=maybe --ssh host")),
        Parsed::Invalid(vec!["typo".into(), "terminfo".into(), "ssh".into()])
    );
    let message = ssh::invalid_message(&["typo".into()]);
    assert!(message.starts_with("Error: unknown flag `--typo`.\n\nUsage: voyager7 +ssh"));
}

#[test]
fn destinations_come_from_ssh_g_output() {
    let cases = [
        (
            "user alice\nhostname example.com\nport 22\nidentityfile ~/.ssh/id\n",
            Some("alice@example.com"),
        ),
        (
            "hostname example.com\r\nport 22\r\nuser alice\r\n",
            Some("alice@example.com"),
        ),
        ("user alice\nport 22\n", None),
        ("hostname example.com\nport 22\n", None),
        ("", None),
        ("user alice\nhostname ::1\n", Some("alice@::1")),
        (
            "port 2222\nuser alice\nhostname example.com\n",
            Some("alice@example.com:2222"),
        ),
        (
            "user alice\nhostname ::1\nport 2222\n",
            Some("alice@[::1]:2222"),
        ),
    ];
    for (output, expected) in cases {
        let destination = parse_destination(output);
        assert_eq!(destination.as_deref(), expected, "{output:?}");
        if let Some(key) = destination {
            assert!(ssh_cache::is_valid_key(&key), "{key}");
        }
    }
}

#[test]
fn arguments_are_quoted_for_the_windows_command_line() {
    assert_eq!(quote("plain"), "plain");
    assert_eq!(quote(""), "\"\"");
    assert_eq!(quote("two words"), "\"two words\"");
    assert_eq!(
        quote(r"C:\Program Files\Git\"),
        r#""C:\Program Files\Git\\""#
    );
    assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
    assert_eq!(quote(r#"a\"b"#), r#""a\\\"b""#);
    assert_eq!(quote(r"a\b"), r"a\b");
    assert_eq!(quote("line\nnext"), "\"line\nnext\"");
    assert_eq!(command_line(&args("ssh -p 22 host")), "ssh -p 22 host");
}

#[derive(Default)]
struct Memory(Option<Vec<u8>>);

impl Store for Memory {
    fn path(&self) -> &'static str {
        "cache"
    }
    fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.clone())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0 = Some(bytes.to_vec());
        Ok(())
    }
    fn delete(&mut self) -> Result<(), String> {
        self.0 = None;
        Ok(())
    }
}

/// Records what +ssh asks of the machine.
#[derive(Default)]
struct Fake {
    config: Option<String>,
    install_fails: bool,
    exit: Option<Result<u32, String>>,
    cache: Memory,
    no_cache: bool,
    installs: Vec<(Vec<String>, Vec<u8>)>,
    execs: Vec<(Vec<String>, Option<String>)>,
    stderr: String,
}

impl Host for Fake {
    fn configuration(&mut self, argv: &[String]) -> Option<String> {
        assert_eq!(argv.get(1).map(String::as_str), Some("-G"));
        self.config.clone()
    }
    fn install(&mut self, argv: &[String], entry: &[u8]) -> bool {
        self.installs.push((argv.to_vec(), entry.to_vec()));
        !self.install_fails
    }
    fn exec(&mut self, argv: &[String], term: Option<&str>) -> Result<u32, String> {
        self.execs.push((argv.to_vec(), term.map(String::from)));
        self.exit.clone().unwrap_or(Ok(0))
    }
    fn cache(&mut self) -> Result<&mut dyn Store, String> {
        if self.no_cache {
            return Err("EnvironmentVariableNotFound".into());
        }
        Ok(&mut self.cache)
    }
    fn now(&self) -> i64 {
        1000
    }
    fn stderr(&mut self, text: &str) {
        self.stderr.push_str(text);
    }
}

const TERMINFO: Terminfo<'static> = Terminfo {
    entry: b"xterm-ghostty|ghostty|Ghostty,\n\tam,\n",
    version: "860e8a15d1629e63",
};

fn fake() -> Fake {
    Fake {
        config: Some("user sal\nhostname 192.168.122.1\nport 2242\n".into()),
        ..Fake::default()
    }
}

#[test]
fn the_first_connection_installs_terminfo_and_the_next_one_skips_it() {
    let mut host = fake();
    let o = options("-F cfg host");
    assert_eq!(ssh::run(&o, TERMINFO, &mut host), 0);
    let (argv, entry) = &host.installs[0];
    assert_eq!(
        argv[..10].join(" "),
        "ssh -o ControlMaster=no -o ControlPath=none -T -o RemoteCommand=none -o ClearAllForwardings=yes"
    );
    assert_eq!(&argv[10..12], ["-F", "cfg"]);
    assert_eq!(argv[12], "host");
    assert!(argv[13].contains("tic -x - 2>/dev/null"));
    assert_eq!(entry, TERMINFO.entry);
    let (argv, term) = &host.execs[0];
    assert_eq!(
        argv.join(" "),
        "ssh -o SendEnv=COLORTERM -o SendEnv=TERM_PROGRAM -o SendEnv=TERM_PROGRAM_VERSION -F cfg host"
    );
    assert_eq!(term.as_deref(), Some(TERM_GHOSTTY));
    assert_eq!(
        host.stderr,
        "Setting up xterm-ghostty terminfo on sal@192.168.122.1:2242...\n"
    );
    let cached = String::from_utf8(host.cache.0.clone().unwrap()).unwrap();
    assert_eq!(cached, "sal@192.168.122.1:2242|1000|860e8a15d1629e63\n");

    host.stderr.clear();
    assert_eq!(ssh::run(&o, TERMINFO, &mut host), 0);
    assert_eq!(host.installs.len(), 1, "cached: no second install");
    assert_eq!(host.execs[1].1.as_deref(), Some(TERM_GHOSTTY));
    assert_eq!(host.stderr, "");
}

#[test]
fn a_failed_install_falls_back_to_xterm_256color_and_caches_nothing() {
    let mut host = Fake {
        install_fails: true,
        ..fake()
    };
    assert_eq!(ssh::run(&options("host"), TERMINFO, &mut host), 0);
    assert_eq!(host.execs[0].1.as_deref(), Some(TERM_FALLBACK));
    assert!(
        host.stderr
            .ends_with("Warning: failed to install terminfo: InstallFailed\n")
    );
    assert_eq!(host.cache.0, None);
}

#[test]
fn only_a_successful_session_is_cached() {
    let mut host = Fake {
        exit: Some(Ok(255)),
        ..fake()
    };
    assert_eq!(ssh::run(&options("host"), TERMINFO, &mut host), 255);
    assert_eq!(host.execs[0].1.as_deref(), Some(TERM_GHOSTTY));
    assert_eq!(host.cache.0, None);
}

#[test]
fn flags_turn_each_step_off() {
    let mut host = fake();
    assert_eq!(
        ssh::run(&options("--terminfo=false host"), TERMINFO, &mut host),
        0
    );
    assert!(host.installs.is_empty());
    assert_eq!(host.execs[0].1.as_deref(), Some(TERM_FALLBACK));
    assert!(host.execs[0].0.contains(&"SendEnv=COLORTERM".to_string()));

    let mut host = fake();
    ssh::run(
        &options("--forward-env=false --terminfo=false host"),
        TERMINFO,
        &mut host,
    );
    assert_eq!(
        host.execs[0],
        (args("ssh host"), None),
        "environment left alone"
    );

    let mut host = fake();
    ssh::run(&options("--forward-env=false host"), TERMINFO, &mut host);
    assert_eq!(host.execs[0], (args("ssh host"), Some(TERM_GHOSTTY.into())));

    let mut host = fake();
    ssh::run(&options("--cache=false host"), TERMINFO, &mut host);
    ssh::run(&options("--cache=false host"), TERMINFO, &mut host);
    assert_eq!(host.installs.len(), 2, "every connection installs");
    assert_eq!(host.cache.0, None, "and nothing is recorded");
}

#[test]
fn verbose_reports_each_step() {
    let mut host = fake();
    ssh::run(&options("--verbose host"), TERMINFO, &mut host);
    let lines: Vec<&str> = host.stderr.lines().collect();
    assert_eq!(
        lines[0],
        "+ssh: dest: sal@192.168.122.1:2242 (not cached, will install)"
    );
    assert_eq!(
        lines[1],
        "Setting up xterm-ghostty terminfo on sal@192.168.122.1:2242..."
    );
    assert!(lines[2].starts_with("+ssh: exec: ssh -o ControlMaster=no"));
    assert!(
        host.installs[0]
            .0
            .last()
            .unwrap()
            .contains("tic -x - && exit 0"),
        "remote errors stay visible"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("+ssh: exec: ssh -o SendEnv=COLORTERM"))
    );
    assert_eq!(lines[lines.len() - 2], "+ssh: exit: 0");
    assert_eq!(
        lines[lines.len() - 1],
        "+ssh: cache: wrote sal@192.168.122.1:2242"
    );
}

#[test]
fn problems_before_ssh_are_warnings_and_ssh_still_runs() {
    let mut host = Fake {
        config: None,
        ..fake()
    };
    assert_eq!(ssh::run(&options("host"), TERMINFO, &mut host), 0);
    assert_eq!(
        host.stderr,
        "Warning: could not resolve ssh destination; skipping terminfo install\n"
    );
    assert_eq!(host.execs[0].1.as_deref(), Some(TERM_FALLBACK));

    let mut host = Fake {
        no_cache: true,
        ..fake()
    };
    ssh::run(&options("host"), TERMINFO, &mut host);
    assert!(
        host.stderr
            .contains("terminfo cache unavailable: EnvironmentVariableNotFound")
    );
    assert!(host.installs.is_empty());

    // A destination that cannot be a key (a Windows domain user) installs
    // every time without a warning, as upstream.
    let mut host = Fake {
        config: Some("user dom\\me\nhostname h\n".into()),
        ..fake()
    };
    ssh::run(&options("--verbose h"), TERMINFO, &mut host);
    assert!(!host.stderr.contains("Warning"));
    assert!(
        host.stderr
            .contains("+ssh: cache: skipped dom\\me@h: InvalidCacheKey")
    );
}

#[test]
fn ssh_that_cannot_start_or_no_arguments_are_errors() {
    let mut host = Fake {
        exit: Some(Err("FileNotFound".into())),
        config: None,
        ..fake()
    };
    assert_eq!(
        ssh::run(&options("--ssh=nossh host"), TERMINFO, &mut host),
        1
    );
    assert!(
        host.stderr
            .ends_with("Error: failed to run nossh: FileNotFound\n")
    );
    let mut host = fake();
    assert_eq!(ssh::run(&options("--verbose"), TERMINFO, &mut host), 2);
    assert!(
        host.stderr
            .starts_with("Error: no ssh arguments provided.\n\nUsage:")
    );
    assert!(host.execs.is_empty());
}

#[test]
fn the_install_connection_gets_no_terminal_forwards_or_remote_command() {
    let install = |line: &str| ssh::install_args(&args(line)).map(|a| a.join(" "));
    // The session's -tt, forwards and command would make tic wait forever on a pty.
    assert_eq!(
        install("-tt -L 8080:x:80 -p 2222 -i C:\\k host htop -d 5").as_deref(),
        Some("-p 2222 -i C:\\k host")
    );
    assert_eq!(
        install("-vAtp2222 host").as_deref(),
        Some("-v -p 2222 host")
    );
    assert_eq!(
        install("host -l me -N -f").as_deref(),
        Some("-l me host"),
        "options after the destination"
    );
    assert_eq!(
        install("-o RequestTTY=force -J jump host ls -la").as_deref(),
        Some("-o RequestTTY=force -J jump host")
    );
    assert_eq!(
        install("-W h:22 -D 1080 -S ctl -O check -- host").as_deref(),
        Some("host")
    );
    assert_eq!(
        install("-46Cq -F cfg h").as_deref(),
        Some("-4 -6 -C -q -F cfg h")
    );
    assert_eq!(
        install("-p"),
        None,
        "a value option at the end leaves no destination"
    );
    assert_eq!(install("-t -v"), None);

    let mut host = fake();
    let o = options("-tt -R 9000:localhost:9000 host tmux attach");
    assert_eq!(ssh::run(&o, TERMINFO, &mut host), 0);
    let install = &host.installs[0].0;
    assert!(install.contains(&"-T".to_string()));
    assert!(
        !install
            .iter()
            .any(|a| a == "-tt" || a == "tmux" || a == "-R")
    );
    assert_eq!(install[install.len() - 2], "host");
    let exec = &host.execs[0].0;
    assert_eq!(
        exec[7..].join(" "),
        "-tt -R 9000:localhost:9000 host tmux attach",
        "the session is unchanged"
    );
}
