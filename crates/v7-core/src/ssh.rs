//! `+ssh`: run `ssh` with the terminal set up on the remote host, as pinned
//! Ghostty's `src/cli/ssh.zig` does. It forwards `COLORTERM`, `TERM_PROGRAM`
//! and `TERM_PROGRAM_VERSION` with `SendEnv`, installs the `xterm-ghostty`
//! terminfo entry with the remote `tic` once per destination (recorded in
//! [`crate::ssh_cache`]), and sets `TERM` to `xterm-ghostty` where that entry
//! exists and `xterm-256color` everywhere else. Process and file work goes
//! through [`Host`], so the whole flow is tested without Windows.
extern crate alloc;
use crate::ssh_cache::{self, Store};
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;

/// The `TERM` for a host with Ghostty's terminfo entry.
pub const TERM_GHOSTTY: &str = "xterm-ghostty";
/// The `TERM` for every other host; almost every system knows it.
pub const TERM_FALLBACK: &str = "xterm-256color";

/// Printed after an argument error, as Ghostty's `usage`.
pub const USAGE: &str = "Usage: voyager7 +ssh [flags] [--] <ssh args...>

Flags:
  --forward-env[=bool]  Send Voyager7 env vars to the remote. Default: true.
  --terminfo[=bool]     Install the xterm-ghostty terminfo on first connect. Default: true.
  --cache[=bool]        Use the terminfo install cache. Default: true.
  --ssh=<path>          Path to the ssh binary. Default: first `ssh` on PATH.
  --verbose             Print +ssh status lines to stderr.
  --help                Show full help.

ssh flags and the destination go after +ssh's own flags (or after `--`).
";

/// The `ssh` options that send the terminal's identity.
const SEND_ENV: [&str; 6] = [
    "-o",
    "SendEnv=COLORTERM",
    "-o",
    "SendEnv=TERM_PROGRAM",
    "-o",
    "SendEnv=TERM_PROGRAM_VERSION",
];

/// The install connection's own settings, ahead of the user's so they win
/// (ssh keeps the first value it reads). It joins no multiplexed connection:
/// Ghostty makes it a private short-lived master (`ControlMaster=yes`,
/// `ControlPersist=no`, a temporary `ControlPath`), which Win32-OpenSSH cannot
/// create. It gets no terminal (`-T`), runs no `RemoteCommand` and forwards no
/// ports, whatever the command line or ssh config asks for the session, so
/// `tic` reads the entry from a pipe and sees its end.
const ISOLATE: [&str; 9] = [
    "-o",
    "ControlMaster=no",
    "-o",
    "ControlPath=none",
    "-T",
    "-o",
    "RemoteCommand=none",
    "-o",
    "ClearAllForwardings=yes",
];

/// ssh's options that take a value (OpenSSH `ssh.c` getopt string).
const VALUE_OPTIONS: &str = "bceilmopBDEFIJLOPQRSWw";
/// Options the install connection keeps: how to reach and log in to the
/// host, and how much to report. The rest shape the session (terminal,
/// forwarding, background, control commands) and are left out.
const KEPT_VALUE_OPTIONS: &str = "bcilmopBEFIJP";
const KEPT_FLAGS: &str = "1246aCkKqvy";

/// The install connection's arguments from the session's: the options in
/// [`KEPT_VALUE_OPTIONS`] and [`KEPT_FLAGS`] and the destination, without
/// `-t`, `-tt`, `-N`, forwards or a remote command. Upstream passes every
/// argument, so `ghostty +ssh -tt host cmd` waits forever on `tic`. Options
/// may follow the destination, as ssh allows; the first argument after it
/// that is not an option starts the remote command. `None` without a
/// destination.
#[must_use]
pub fn install_args(args: &[String]) -> Option<Vec<String>> {
    let mut kept = Vec::new();
    let mut destination = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            destination = destination.or_else(|| rest.next().cloned());
            break;
        }
        let Some(group) = arg.strip_prefix('-').filter(|g| !g.is_empty()) else {
            if destination.is_some() {
                break;
            }
            destination = Some(arg.clone());
            continue;
        };
        for (index, option) in group.char_indices() {
            if !VALUE_OPTIONS.contains(option) {
                if KEPT_FLAGS.contains(option) {
                    kept.push(format!("-{option}"));
                }
                continue;
            }
            let attached = group.get(index + option.len_utf8()..).unwrap_or_default();
            let value = if attached.is_empty() {
                rest.next().cloned()
            } else {
                Some(attached.into())
            };
            if let Some(value) = value
                && KEPT_VALUE_OPTIONS.contains(option)
            {
                kept.push(format!("-{option}"));
                kept.push(value);
            }
            break;
        }
    }
    kept.push(destination?);
    Some(kept)
}

/// The remote install, run by the login shell with the entry on stdin.
#[must_use]
pub const fn install_script(verbose: bool) -> &'static str {
    if verbose {
        "command -v tic >/dev/null 2>&1 || exit 1\nmkdir -p ~/.terminfo 2>/dev/null && tic -x - && exit 0\nexit 1"
    } else {
        "command -v tic >/dev/null 2>&1 || exit 1\nmkdir -p ~/.terminfo 2>/dev/null && tic -x - 2>/dev/null && exit 0\nexit 1"
    }
}

/// Ghostty's `parseBool`.
#[must_use]
pub fn parse_bool(text: &str) -> Option<bool> {
    match text {
        "1" | "t" | "T" | "true" => Some(true),
        "0" | "f" | "F" | "false" => Some(false),
        _ => None,
    }
}

/// The parsed `+ssh` command line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Ghostty's options, one per flag.
pub struct Options {
    pub forward_env: bool,
    pub terminfo: bool,
    pub cache: bool,
    pub ssh: String,
    pub verbose: bool,
    /// Everything from the first argument that is not one of ours.
    pub ssh_args: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            forward_env: true,
            terminfo: true,
            cache: true,
            ssh: "ssh".into(),
            verbose: false,
            ssh_args: Vec::new(),
        }
    }
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Options),
    /// `--help` among our flags.
    Help,
    /// Flags Ghostty would report, in order (`unknown flag` for each).
    Invalid(Vec<String>),
}

/// Ghostty's `Options` parse with `parseManuallyHook`: our `--flags` come
/// first; `--` or the first argument without `--` starts ssh's arguments,
/// which then pass through unchanged. `+word` arguments are skipped, as
/// Ghostty's argument iterator skips the action.
#[must_use]
pub fn parse(args: &[String]) -> Parsed {
    let mut options = Options::default();
    let mut invalid = Vec::new();
    let mut rest = args.iter().filter(|a| !a.starts_with('+'));
    while let Some(arg) = rest.next() {
        if arg == "--" {
            options.ssh_args.extend(rest.cloned());
            break;
        }
        // ADR 0010: -h is help for every action. Upstream would run `ssh -h`,
        // which only prints ssh's usage.
        if arg == "-h" {
            return Parsed::Help;
        }
        let Some(flag) = arg.strip_prefix("--") else {
            options.ssh_args.push(arg.clone());
            options.ssh_args.extend(rest.cloned());
            break;
        };
        if flag == "help" {
            return Parsed::Help;
        }
        let (key, value) = flag
            .split_once('=')
            .map_or((flag, None), |(k, v)| (k, Some(v)));
        if !set(&mut options, key, value) {
            invalid.push(key.into());
        }
    }
    if invalid.is_empty() {
        Parsed::Run(options)
    } else {
        Parsed::Invalid(invalid)
    }
}

fn set(options: &mut Options, key: &str, value: Option<&str>) -> bool {
    let flag = match key {
        "forward-env" => &mut options.forward_env,
        "terminfo" => &mut options.terminfo,
        "cache" => &mut options.cache,
        "verbose" => &mut options.verbose,
        "ssh" => {
            return value.is_some_and(|path| {
                options.ssh = path.into();
                true
            });
        }
        _ => return false,
    };
    match value.map_or(Some(true), parse_bool) {
        Some(on) => {
            *flag = on;
            true
        }
        None => false,
    }
}

/// Ghostty's `parseDestination` over `ssh -G` output: `user@host`, with
/// `:port` (and `[ipv6]` brackets) when the port is not 22. Lines may end
/// in CRLF, as Win32-OpenSSH writes them.
#[must_use]
pub fn parse_destination(output: &str) -> Option<String> {
    let (mut user, mut host, mut port) = ("", "", "");
    for line in output.split('\n').map(|l| l.trim_end_matches('\r')) {
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        match key {
            "user" => user = value,
            "hostname" => host = value,
            "port" => port = value,
            _ => {}
        }
        if !user.is_empty() && !host.is_empty() && !port.is_empty() {
            break;
        }
    }
    if user.is_empty() || host.is_empty() {
        return None;
    }
    Some(if port.is_empty() || port == "22" {
        format!("{user}@{host}")
    } else if host.contains(':') {
        format!("{user}@[{host}]:{port}")
    } else {
        format!("{user}@{host}:{port}")
    })
}

/// One argument quoted for a Windows command line (the CRT's rules, which
/// Win32-OpenSSH and MSYS2 programs both parse).
#[must_use]
pub fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']) {
        return arg.into();
    }
    let mut text = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        // Backslashes are literal unless a quote follows: then each doubles
        // and one more escapes the quote.
        let count = if c == '"' { slashes * 2 + 1 } else { slashes };
        text.extend(core::iter::repeat_n('\\', count));
        text.push(c);
        slashes = 0;
    }
    // Backslashes before the closing quote are doubled.
    text.extend(core::iter::repeat_n('\\', slashes * 2));
    text.push('"');
    text
}

/// A whole command line from `argv`.
#[must_use]
pub fn command_line(argv: &[String]) -> String {
    let quoted: Vec<String> = argv.iter().map(|a| quote(a)).collect();
    quoted.join(" ")
}

/// The machine `+ssh` runs on.
pub trait Host {
    /// `ssh -G <args>`'s standard output, or `None` when it did not exit 0.
    fn configuration(&mut self, argv: &[String]) -> Option<String>;
    /// Run the install command with `entry` on its standard input, its
    /// output discarded and its errors shown; whether it started and exited 0.
    fn install(&mut self, argv: &[String], entry: &[u8]) -> bool;
    /// Run ssh on this console and wait. `term` replaces `TERM` for it.
    /// # Errors
    /// Returns a failure to start it, named as Zig names errors.
    fn exec(&mut self, argv: &[String], term: Option<&str>) -> Result<u32, String>;
    /// The cache file, or why there is none.
    /// # Errors
    /// Returns the reason, named as Zig names errors.
    fn cache(&mut self) -> Result<&mut dyn Store, String>;
    /// Seconds since 1970.
    fn now(&self) -> i64;
    /// Write to standard error now (before ssh shares the console).
    fn stderr(&mut self, text: &str);
}

/// The terminfo entry this build installs.
#[derive(Debug, Clone, Copy)]
pub struct Terminfo<'a> {
    pub entry: &'a [u8],
    pub version: &'a str,
}

/// Run `+ssh` for parsed `options`; returns ssh's exit status, 1 when it
/// could not start, or 2 for a usage error.
pub fn run(options: &Options, terminfo: Terminfo<'_>, host: &mut dyn Host) -> u32 {
    if options.ssh_args.is_empty() {
        host.stderr(&format!("Error: no ssh arguments provided.\n\n{USAGE}"));
        return 2;
    }
    let (term, destination) = session(options, terminfo, host);
    let mut argv = Vec::from([options.ssh.clone()]);
    if options.forward_env {
        argv.extend(SEND_ENV.map(String::from));
    }
    argv.extend(options.ssh_args.iter().cloned());
    verbose(options, host, &format!("exec: {}", argv.join(" ")));
    // ssh sends TERM itself when it opens a terminal, so it needs no AcceptEnv
    // and no SetEnv that would replace the user's own.
    let term = (options.forward_env || options.terminfo).then_some(term);
    let code = match host.exec(&argv, term) {
        Ok(code) => code,
        Err(error) => {
            host.stderr(&format!("Error: failed to run {}: {error}\n", options.ssh));
            return 1;
        }
    };
    verbose(options, host, &format!("exit: {code}"));
    if code == 0
        && let Some(destination) = destination
    {
        record(options, terminfo, host, &destination);
    }
    code
}

/// The `TERM` to send, and the destination to cache once ssh succeeds.
fn session(
    options: &Options,
    terminfo: Terminfo<'_>,
    host: &mut dyn Host,
) -> (&'static str, Option<String>) {
    if !options.terminfo {
        return (TERM_FALLBACK, None);
    }
    let mut argv = Vec::from([options.ssh.clone(), "-G".into()]);
    argv.extend(options.ssh_args.iter().cloned());
    let Some(destination) = host
        .configuration(&argv)
        .as_deref()
        .and_then(parse_destination)
    else {
        warn(
            host,
            "could not resolve ssh destination; skipping terminfo install",
        );
        return (TERM_FALLBACK, None);
    };
    if options.cache {
        let cached = match host.cache() {
            Ok(store) => ssh_cache::contains(store, &destination, terminfo.version)
                .map_err(|e| (e, store.path().into())),
            Err(error) => {
                warn(
                    host,
                    &format!("voyager7 terminfo cache unavailable: {error}"),
                );
                return (TERM_FALLBACK, None);
            }
        };
        let cached = cached.unwrap_or_else(|(error, path): (ssh_cache::Error, String)| {
            if error.is_failure() {
                warn(host, &format!("unable to read the cache '{path}': {error}"));
            }
            false
        });
        if cached {
            verbose(
                options,
                host,
                &format!("dest: {destination} (cached, skipping install)"),
            );
            return (TERM_GHOSTTY, None);
        }
        verbose(
            options,
            host,
            &format!("dest: {destination} (not cached, will install)"),
        );
    } else {
        verbose(
            options,
            host,
            &format!("dest: {destination} (cache disabled, will install)"),
        );
    }
    host.stderr(&format!(
        "Setting up xterm-ghostty terminfo on {destination}...\n"
    ));
    if !install(options, terminfo, host) {
        return (TERM_FALLBACK, None);
    }
    (TERM_GHOSTTY, options.cache.then_some(destination))
}

/// Pipe the entry into the remote `tic`; whether it succeeded (a warning
/// says why not).
fn install(options: &Options, terminfo: Terminfo<'_>, host: &mut dyn Host) -> bool {
    let Some(install) = install_args(&options.ssh_args) else {
        warn(
            host,
            "could not resolve ssh destination; skipping terminfo install",
        );
        return false;
    };
    let mut argv = Vec::from([options.ssh.clone()]);
    argv.extend(ISOLATE.map(String::from));
    argv.extend(install);
    argv.push(install_script(options.verbose).into());
    verbose(options, host, &format!("exec: {}", argv.join(" ")));
    if !host.install(&argv, terminfo.entry) {
        warn(host, "failed to install terminfo: InstallFailed");
        return false;
    }
    true
}

fn record(options: &Options, terminfo: Terminfo<'_>, host: &mut dyn Host, destination: &str) {
    let now = host.now();
    let result = host
        .cache()
        .map_err(|e| (ssh_cache::Error::Io(e), String::new()))
        .and_then(|store| {
            ssh_cache::add(store, destination, terminfo.version, now)
                .map_err(|e| (e, store.path().into()))
        });
    match result {
        Ok(()) => verbose(options, host, &format!("cache: wrote {destination}")),
        Err((error, path)) if error.is_failure() => warn(
            host,
            &format!("unable to add '{destination}' to the cache '{path}': {error}"),
        ),
        Err((error, _)) => verbose(
            options,
            host,
            &format!("cache: skipped {destination}: {error}"),
        ),
    }
}

fn verbose(options: &Options, host: &mut dyn Host, text: &str) {
    if options.verbose {
        host.stderr(&format!("+ssh: {text}\n"));
    }
}

fn warn(host: &mut dyn Host, text: &str) {
    let mut line = String::from("Warning: ");
    let _ = writeln!(line, "{text}");
    host.stderr(&line);
}

/// Ghostty's report for flags it does not accept, then the usage.
#[must_use]
pub fn invalid_message(keys: &[String]) -> String {
    let mut text = String::new();
    for key in keys {
        if key.is_empty() {
            text.push_str("Error: unknown field\n");
        } else {
            let _ = writeln!(text, "Error: unknown flag `--{key}`.");
        }
    }
    let _ = write!(text, "\n{USAGE}");
    text
}
