//! Voyager7 as the default terminal through a hook in Explorer (ADR 0015).
//!
//! This is the platform-free part, shared by the hook DLL (`src/dll.rs`), the
//! watcher that loads it and the agent it starts: which `CreateProcess` calls
//! are taken over, the agent's command line, the configuration block the
//! watcher writes into a host process, and the PE subsystem check. Nothing
//! here allocates: the DLL runs inside Explorer without an allocator.
#![no_std]
#[cfg(test)]
extern crate std;

pub mod line;

/// `CreateProcess` creation flags (processthreadsapi.h / "Process Creation Flags").
pub mod flags {
    pub const DEBUG_PROCESS: u32 = 0x0000_0001;
    pub const DEBUG_ONLY_THIS_PROCESS: u32 = 0x0000_0002;
    pub const CREATE_SUSPENDED: u32 = 0x0000_0004;
    pub const DETACHED_PROCESS: u32 = 0x0000_0008;
    pub const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    pub const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
    pub const CREATE_PROTECTED_PROCESS: u32 = 0x0004_0000;
    pub const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
    pub const CREATE_SECURE_PROCESS: u32 = 0x0040_0000;
    pub const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    pub const CREATE_DEFAULT_ERROR_MODE: u32 = 0x0400_0000;
    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// The priority-class flags (`IDLE_PRIORITY_CLASS` …
    /// `ABOVE_NORMAL_PRIORITY_CLASS`).
    pub const PRIORITY_CLASSES: u32 = 0x0000_c1e0;
    /// `STARTUPINFO.dwFlags`.
    pub const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
    pub const STARTF_FORCEOFFFEEDBACK: u32 = 0x0000_0080;
    pub const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
}
use flags::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_DEFAULT_ERROR_MODE, CREATE_NEW_CONSOLE, CREATE_NO_WINDOW,
    CREATE_PROTECTED_PROCESS, CREATE_SECURE_PROCESS, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    DEBUG_ONLY_THIS_PROCESS, DEBUG_PROCESS, DETACHED_PROCESS, EXTENDED_STARTUPINFO_PRESENT,
    PRIORITY_CLASSES, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES,
};

/// Flags that make a start something other than "a console program opening its
/// own window": no console, no window, a debugger, or a protected process.
///
/// `CREATE_SUSPENDED` and `EXTENDED_STARTUPINFO_PRESENT` are not among them:
/// Windows 7's `ShellExecuteEx` (Explorer, the Run box) starts every program
/// with both (`0x04080414`: also `CREATE_NEW_CONSOLE`,
/// `CREATE_UNICODE_ENVIRONMENT`, `CREATE_DEFAULT_ERROR_MODE`) and resumes it
/// itself. The agent gets both from the caller instead ([`agent_flags`]).
const LEAVE_ALONE: u32 = DEBUG_PROCESS
    | DEBUG_ONLY_THIS_PROCESS
    | DETACHED_PROCESS
    | CREATE_NO_WINDOW
    | CREATE_PROTECTED_PROCESS
    | CREATE_SECURE_PROCESS;

/// `ShowWindow` commands that show a normal or maximized window. Hidden
/// (`SW_HIDE`) and minimized starts keep their console, as Windows' own
/// delegation does (ADR 0014).
const fn shown(command: u16) -> bool {
    matches!(command, 1 | 3 | 4 | 5 | 8 | 9 | 10)
}

/// What the hook knows about a `CreateProcess` call before creating anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Call {
    /// `dwCreationFlags`.
    pub flags: u32,
    /// `STARTUPINFO.dwFlags`.
    pub startup: u32,
    /// `STARTUPINFO.wShowWindow` (used only with `STARTF_USESHOWWINDOW`).
    pub show: u16,
    /// The calling process has a console that a child would inherit.
    pub caller_console: bool,
}

/// Whether this call may open a new console window, so the program is worth
/// creating suspended and checking (ADR 0015, "Decision, per call").
#[must_use]
pub const fn candidate(call: Call) -> bool {
    if call.flags & LEAVE_ALONE != 0 {
        return false;
    }
    if call.caller_console && call.flags & CREATE_NEW_CONSOLE == 0 {
        return false;
    }
    if call.startup & STARTF_USESTDHANDLES != 0 {
        return false;
    }
    call.startup & STARTF_USESHOWWINDOW == 0 || shown(call.show)
}

/// The creation flags the agent is started with: the caller's environment
/// encoding, priority, error mode, job breakaway, suspension (the caller
/// resumes the process it gets back) and attribute list, never its console
/// or process-group flags.
///
/// `EXTENDED_STARTUPINFO_PRESENT` is kept only when the caller's
/// `STARTUPINFOEX` carries an attribute list (`attribute_list`): the agent's
/// `STARTUPINFO.cb` follows this flag, and `CreateProcess` rejects the
/// extended flag with a plain `STARTUPINFO` size.
#[must_use]
pub const fn agent_flags(caller: u32, attribute_list: bool) -> u32 {
    let kept = caller
        & (CREATE_UNICODE_ENVIRONMENT
            | PRIORITY_CLASSES
            | CREATE_DEFAULT_ERROR_MODE
            | CREATE_BREAKAWAY_FROM_JOB
            | CREATE_SUSPENDED
            | EXTENDED_STARTUPINFO_PRESENT);
    if attribute_list {
        kept
    } else {
        kept & !EXTENDED_STARTUPINFO_PRESENT
    }
}

/// `IMAGE_SUBSYSTEM_WINDOWS_CUI`.
pub const CONSOLE_SUBSYSTEM: u16 = 3;

/// The `Subsystem` field of a PE image from its first bytes (DOS header, NT
/// headers), PE32 or PE32+; `None` when the bytes are not a PE image.
#[must_use]
pub fn subsystem(header: &[u8]) -> Option<u16> {
    let word = |at: usize| -> Option<u16> {
        let bytes = header.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]))
    };
    let pe = usize::from(word(0x3c)?) | usize::from(word(0x3e)?) << 16;
    if word(0)? != 0x5a4d || word(pe)? != 0x4550 || word(pe.checked_add(2)?)? != 0 {
        return None;
    }
    let optional = pe.checked_add(24)?;
    if !matches!(word(optional)?, 0x10b | 0x20b) {
        return None;
    }
    // `Subsystem` sits at offset 68 in both optional-header formats.
    word(optional.checked_add(68)?)
}

/// Programs that always keep their own console window: Voyager7 itself (its
/// CLI launcher is a console program) and console hosts.
const BUILT_IN: [&[u8]; 4] = [
    b"voyager7.exe",
    b"voyager7.com",
    b"conhost.exe",
    b"openconsole.exe",
];

/// The file-name part of a Windows path.
#[must_use]
pub fn file_name(path: &[u16]) -> &[u16] {
    path.iter()
        .rposition(|&c| c == u16::from(b'\\') || c == u16::from(b'/'))
        .and_then(|i| path.get(i + 1..))
        .unwrap_or(path)
}

const fn lower(c: u16) -> u16 {
    if c >= b'A' as u16 && c <= b'Z' as u16 {
        c + 32
    } else {
        c
    }
}

fn same_name(name: &[u16], other: impl ExactSizeIterator<Item = u16>) -> bool {
    name.len() == other.len() && name.iter().zip(other).all(|(&a, b)| lower(a) == lower(b))
}

/// Whether the image at `path` (with this `subsystem`) opens in Voyager7:
/// a console program that is neither built in nor on `exclude`, a list of file
/// names separated by `,` or `|` (spaces around names are ignored).
#[must_use]
pub fn takes(subsystem: u16, path: &[u16], exclude: &[u16]) -> bool {
    if subsystem != CONSOLE_SUBSYSTEM {
        return false;
    }
    let name = file_name(path);
    if BUILT_IN
        .iter()
        .any(|built_in| same_name(name, built_in.iter().map(|&b| u16::from(b))))
    {
        return false;
    }
    !exclude
        .split(|&c| c == u16::from(b',') || c == u16::from(b'|'))
        .map(trim)
        .any(|excluded| !excluded.is_empty() && same_name(name, excluded.iter().copied()))
}

fn trim(mut text: &[u16]) -> &[u16] {
    while let [first, rest @ ..] = text
        && *first == u16::from(b' ')
    {
        text = rest;
    }
    while let [rest @ .., last] = text
        && *last == u16::from(b' ')
    {
        text = rest;
    }
    text
}

/// The agent's first argument (ADR 0015).
pub const AGENT_SWITCH: &str = "--v7-defterm-agent";
/// The watcher's argument.
pub const WATCH_SWITCH: &str = "--v7-defterm-watch";

/// The agent's command line: `"<exe>" --v7-defterm-agent "<image>"
/// "<command>" <arguments>`, NUL-terminated in `output`. `arguments` is the
/// watcher's already-quoted `--class`/`--config` text. Returns the length with
/// the NUL, or `None` when it does not fit.
#[must_use]
pub fn agent_command(
    exe: &[u16],
    image: &[u16],
    command: &[u16],
    arguments: &[u16],
    output: &mut [u16],
) -> Option<usize> {
    let mut line = line::Line::new(output);
    line.quoted(exe)?;
    line.ascii(b" ")?;
    line.ascii(AGENT_SWITCH.as_bytes())?;
    line.ascii(b" ")?;
    line.quoted(image)?;
    line.ascii(b" ")?;
    line.quoted(command)?;
    if !arguments.is_empty() {
        line.ascii(b" ")?;
        line.units(arguments)?;
    }
    line.finish()
}

/// The block the watcher writes into a host process and passes to
/// `Voyager7DefaultTerminalInstall`. All strings are NUL-terminated UTF-16.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// [`Config::VERSION`]: a DLL refuses a block from another version.
    pub version: u32,
    /// `voyager7.exe`'s full path.
    pub exe: [u16; 520],
    /// `--class`/`--config` for the agent to pass on, already quoted.
    pub arguments: [u16; 1024],
    /// `v7-default-terminal-exclude`.
    pub exclude: [u16; 1024],
}
impl Config {
    pub const VERSION: u32 = 1;
    /// A block with these strings, or `None` when one does not fit.
    #[must_use]
    pub fn new(exe: &str, arguments: &str, exclude: &str) -> Option<Self> {
        let mut config = Self {
            version: Self::VERSION,
            exe: [0; 520],
            arguments: [0; 1024],
            exclude: [0; 1024],
        };
        fill(&mut config.exe, exe)?;
        fill(&mut config.arguments, arguments)?;
        fill(&mut config.exclude, exclude)?;
        Some(config)
    }
    /// The block's bytes, as written into the host.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `Config` is `repr(C)` plain data with no padding-sensitive
        // invariants; reading its bytes is always valid.
        unsafe {
            core::slice::from_raw_parts(
                core::ptr::from_ref(self).cast::<u8>(),
                core::mem::size_of::<Self>(),
            )
        }
    }
}

fn fill(target: &mut [u16], text: &str) -> Option<()> {
    let mut count = 0;
    for unit in text.encode_utf16() {
        if unit == 0 {
            return None;
        }
        *target.get_mut(count)? = unit;
        count += 1;
    }
    // Keep the terminating NUL inside the array.
    (count < target.len()).then_some(())
}

/// The text before the NUL of a fixed-size string.
#[must_use]
pub fn terminated(text: &[u16]) -> &[u16] {
    text.iter()
        .position(|&c| c == 0)
        .and_then(|end| text.get(..end))
        .unwrap_or(text)
}

#[cfg(test)]
mod tests;
