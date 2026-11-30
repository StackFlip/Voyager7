//! `+ssh` and `+ssh-cache` on Windows (ADR 0010): `v7_core::ssh`'s flow and
//! `v7_core::ssh_cache`'s rules over `platform::child` processes and the
//! cache file `%LOCALAPPDATA%\Voyager7\ssh_cache`.
use super::terminfo;
use crate::platform;
use alloc::{format, string::String, vec::Vec};
use v7_core::{ssh, ssh_cache};

/// Run either action with the arguments after the program name; returns
/// the exit status.
pub fn run(action: &str, args: &[String]) -> u32 {
    platform::cli::attach();
    // As upstream, a second `+word` anywhere is a second action.
    if args.iter().filter(|a| a.starts_with('+')).count() > 1 {
        error("Voyager7: multiple actions are not allowed\n");
        return 1;
    }
    if action == "ssh" {
        connect(args)
    } else {
        cache(args)
    }
}

fn connect(args: &[String]) -> u32 {
    let options = match ssh::parse(args) {
        ssh::Parsed::Run(options) => options,
        ssh::Parsed::Help => return help("ssh"),
        ssh::Parsed::Invalid(keys) => {
            error(&ssh::invalid_message(&keys));
            return 2;
        }
    };
    let entry = match super::config::unpack(include_bytes!("data/xterm-ghostty.z")) {
        Ok(entry) => entry,
        Err(message) => {
            error(&format!("Error: {message}\n"));
            return 1;
        }
    };
    let mut host = Windows {
        console: platform::child::share_console(),
        cache: None,
    };
    let terminfo = ssh::Terminfo {
        entry: entry.as_bytes(),
        version: terminfo::VERSION,
    };
    ssh::run(&options, terminfo, &mut host)
}

fn cache(args: &[String]) -> u32 {
    let mut out = ssh_cache::Output::default();
    let outcome = match CacheFile::locate() {
        Ok(mut file) => ssh_cache::run(
            args,
            &mut file,
            terminfo::VERSION,
            platform::child::unix_time(),
            &mut out,
        ),
        Err(name) => {
            out.stderr = format!("Error: unable to determine the cache path: {name}\n");
            ssh_cache::Outcome::Exit(1)
        }
    };
    if !out.stdout.is_empty() && platform::cli::output(&out.stdout, false).is_err() {
        return 1;
    }
    if !out.stderr.is_empty() {
        error(&out.stderr);
    }
    match outcome {
        ssh_cache::Outcome::Exit(code) => code,
        ssh_cache::Outcome::Help => help("ssh-cache"),
    }
}

fn help(action: &str) -> u32 {
    match super::help(action) {
        Ok(()) => 0,
        Err(message) => {
            error(&format!("Voyager7: {message}\n"));
            1
        }
    }
}

fn error(text: &str) {
    if platform::cli::output(text, true).is_err() {
        platform::cli::error_dialog(text);
    }
}

/// A Windows error as the Zig error name Ghostty would print, where one fits.
fn name(code: u32) -> String {
    match code {
        2 | 3 => "FileNotFound".into(),
        5 => "AccessDenied".into(),
        32 | 33 => "FileBusy".into(),
        _ => format!("Windows error {code}"),
    }
}

/// `%LOCALAPPDATA%\Voyager7\ssh_cache`.
struct CacheFile(String);

impl CacheFile {
    fn locate() -> Result<Self, String> {
        let local = platform::fonts::environment("LOCALAPPDATA");
        if local.is_empty() {
            return Err("EnvironmentVariableNotFound".into());
        }
        Ok(Self(format!("{local}\\Voyager7\\ssh_cache")))
    }
}

impl ssh_cache::Store for CacheFile {
    fn path(&self) -> &str {
        &self.0
    }
    fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        match platform::read_file(&self.0) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(2 | 3) => Ok(None),
            Err(1) => Err("InputOutput".into()),
            Err(code) => Err(name(code)),
        }
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        platform::replace_file(&self.0, bytes).map_err(name)
    }
    fn delete(&mut self) -> Result<(), String> {
        platform::delete_file(&self.0).map_err(name)
    }
}

/// This machine, for `v7_core::ssh::run`.
struct Windows {
    console: bool,
    cache: Option<CacheFile>,
}

impl Windows {
    fn spawn(
        &self,
        argv: &[String],
        streams: (
            platform::child::Input<'_>,
            platform::child::Output,
            platform::child::Output,
        ),
    ) -> Result<platform::child::Finished, u32> {
        let program = argv.first().ok_or(87_u32)?;
        let application = platform::child::find(program)?;
        platform::child::run(
            &application,
            &ssh::command_line(argv),
            self.console,
            streams,
        )
    }
}

impl ssh::Host for Windows {
    fn configuration(&mut self, argv: &[String]) -> Option<String> {
        use platform::child::{Input, Output};
        let finished = self
            .spawn(argv, (Input::Null, Output::Capture, Output::Null))
            .ok()?;
        (finished.code == 0).then(|| String::from_utf8_lossy(&finished.stdout).into_owned())
    }
    fn install(&mut self, argv: &[String], entry: &[u8]) -> bool {
        use platform::child::{Input, Output};
        self.spawn(argv, (Input::Bytes(entry), Output::Null, Output::Inherit))
            .is_ok_and(|finished| finished.code == 0)
    }
    fn exec(&mut self, argv: &[String], term: Option<&str>) -> Result<u32, String> {
        use platform::child::{Input, Output};
        if let Some(term) = term {
            platform::child::set_variable("TERM", term).map_err(name)?;
        }
        self.spawn(argv, (Input::Inherit, Output::Inherit, Output::Inherit))
            .map(|finished| finished.code)
            .map_err(name)
    }
    fn cache(&mut self) -> Result<&mut dyn ssh_cache::Store, String> {
        if self.cache.is_none() {
            self.cache = Some(CacheFile::locate()?);
        }
        self.cache
            .as_mut()
            .map(|file| file as &mut dyn ssh_cache::Store)
            .ok_or_else(|| String::from("EnvironmentVariableNotFound"))
    }
    fn now(&self) -> i64 {
        platform::child::unix_time()
    }
    fn stderr(&mut self, text: &str) {
        // Status lines are best effort; a closed stderr must not stop ssh.
        let _ = platform::cli::output(text, true);
    }
}
