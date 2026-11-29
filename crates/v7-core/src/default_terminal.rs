//! Windows' "default terminal application" (console delegation), ADR 0014.
//!
//! Windows 10 22H2 and Windows 11 conhost read two per-user values under
//! `HKCU\Console\%%Startup`: `DelegationConsole` names the COM class of a
//! console host (`IConsoleHandoff`) and `DelegationTerminal` the class of a
//! terminal (`ITerminalHandoff3`). Windows Terminal's settings and the
//! Windows Settings app write the same pair. Voyager7's pair is Microsoft's
//! `OpenConsole` (the class the bundled `OpenConsole.exe` serves, the same one
//! Windows Terminal ships) with Voyager7's own terminal class.
//!
//! This module is the platform-free part: GUID spelling, the pair each choice
//! writes, the handoff handles one Voyager7 process passes to another, and what
//! an uninstall puts back.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};

/// A COM class or interface id.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}
impl Guid {
    /// Parse the registry spelling, `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`, in
    /// either case.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let inner = text.strip_prefix('{')?.strip_suffix('}')?;
        let parts: Vec<&str> = inner.split('-').collect();
        let [first, second, third, fourth, fifth] = parts.as_slice() else {
            return None;
        };
        if [
            first.len(),
            second.len(),
            third.len(),
            fourth.len(),
            fifth.len(),
        ] != [8, 4, 4, 4, 12]
        {
            return None;
        }
        let hex = |s: &str| {
            s.bytes()
                .all(|b| b.is_ascii_hexdigit())
                .then(|| u64::from_str_radix(s, 16).ok())
                .flatten()
        };
        let tail = hex(fourth)? << 48 | hex(fifth)?;
        Some(Self {
            data1: u32::try_from(hex(first)?).ok()?,
            data2: u16::try_from(hex(second)?).ok()?,
            data3: u16::try_from(hex(third)?).ok()?,
            data4: tail.to_be_bytes(),
        })
    }
    /// The braced upper-case spelling `StringFromCLSID` writes.
    #[must_use]
    pub fn braced(&self) -> String {
        let d = self.data4;
        format!(
            "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            self.data1, self.data2, self.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
        )
    }
    /// The 16 bytes of a `GUID` in memory.
    #[must_use]
    pub fn bytes(&self) -> [u8; 16] {
        let mut bytes = [0; 16];
        bytes[..4].copy_from_slice(&self.data1.to_le_bytes());
        bytes[4..6].copy_from_slice(&self.data2.to_le_bytes());
        bytes[6..8].copy_from_slice(&self.data3.to_le_bytes());
        bytes[8..].copy_from_slice(&self.data4);
        bytes
    }
}
const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Guid {
    Guid {
        data1,
        data2,
        data3,
        data4,
    }
}
/// "Let Windows decide".
pub const ZERO: Guid = guid(0, 0, 0, [0; 8]);
/// "Windows Console Host": conhost keeps the console itself.
pub const CONHOST: Guid = guid(
    0xb23d_10c0,
    0xe52e,
    0x411e,
    [0x9d, 0x5b, 0xc0, 0x9f, 0xdf, 0x70, 0x9c, 0x7d],
);
/// Microsoft's release-branded `OpenConsole` `IConsoleHandoff` class. Both the
/// bundled `ConPTY` package's `OpenConsole.exe` and Windows Terminal's serve it.
pub const OPENCONSOLE: Guid = guid(
    0x2eac_a947,
    0x7f5f,
    0x4cfa,
    [0xba, 0x87, 0x8f, 0x7f, 0xbe, 0xef, 0xbe, 0x69],
);
/// Windows Terminal's `ITerminalHandoff3` class.
pub const WINDOWS_TERMINAL: Guid = guid(
    0xe12c_ff52,
    0xa866,
    0x4c77,
    [0x9a, 0x90, 0xf5, 0x70, 0xa7, 0xaa, 0x2c, 0x6b],
);
/// Voyager7's `ITerminalHandoff3` class, served by `voyager7.exe -Embedding`.
pub const VOYAGER7: Guid = guid(
    0x7939_ef47,
    0x5e38,
    0x46c9,
    [0xb3, 0x84, 0x0a, 0xc7, 0xbd, 0xfa, 0x62, 0x9c],
);
/// `OpenConsoleProxy.dll`'s proxy/stub class (release branding).
pub const PROXY_STUB: Guid = guid(
    0x3171_de52,
    0x6efa,
    0x4aef,
    [0x8a, 0x9f, 0xd0, 0x2b, 0xd6, 0x7e, 0x7a, 0x4f],
);
pub const ICONSOLE_HANDOFF: Guid = guid(
    0xe686_c757,
    0x9a35,
    0x4a1c,
    [0xb3, 0xce, 0x0b, 0xcc, 0x8b, 0x5c, 0x69, 0xf4],
);
pub const ITERMINAL_HANDOFF3: Guid = guid(
    0x6f23_da90,
    0x15c5,
    0x4203,
    [0x9d, 0xb0, 0x64, 0xe7, 0x3f, 0x1b, 0x1b, 0x00],
);
pub const IDEFAULT_TERMINAL_MARKER: Guid = guid(
    0x746e_6bc0,
    0xab05,
    0x4e38,
    [0xab, 0x14, 0x71, 0xe8, 0x67, 0x63, 0x14, 0x1f],
);
/// The interfaces Windows Terminal's package routes through the proxy/stub.
pub const PROXIED: [Guid; 3] = [
    ICONSOLE_HANDOFF,
    ITERMINAL_HANDOFF3,
    IDEFAULT_TERMINAL_MARKER,
];

/// One entry of the "Default terminal application" list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Windows,
    Conhost,
    Voyager7,
    WindowsTerminal,
    /// Another delegation pair, such as Windows Terminal Preview or Canary.
    Other,
}
impl Choice {
    /// What a stored pair means, as Windows Terminal reads it: a missing or
    /// zero value on either side is "Let Windows decide", conhost on either
    /// side is conhost.
    #[must_use]
    pub fn of(console: Option<Guid>, terminal: Option<Guid>) -> Self {
        let (Some(console), Some(terminal)) = (console, terminal) else {
            return Self::Windows;
        };
        if console == ZERO || terminal == ZERO {
            Self::Windows
        } else if console == CONHOST || terminal == CONHOST {
            Self::Conhost
        } else if console == OPENCONSOLE && terminal == VOYAGER7 {
            Self::Voyager7
        } else if console == OPENCONSOLE && terminal == WINDOWS_TERMINAL {
            Self::WindowsTerminal
        } else {
            Self::Other
        }
    }
    /// The (console, terminal) pair this choice writes.
    #[must_use]
    pub fn pair(self) -> Option<(Guid, Guid)> {
        match self {
            Self::Windows => Some((ZERO, ZERO)),
            Self::Conhost => Some((CONHOST, CONHOST)),
            Self::Voyager7 => Some((OPENCONSOLE, VOYAGER7)),
            Self::WindowsTerminal => Some((OPENCONSOLE, WINDOWS_TERMINAL)),
            Self::Other => None,
        }
    }
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Let Windows decide",
            Self::Conhost => "Windows Console Host",
            Self::Voyager7 => "Voyager7",
            Self::WindowsTerminal => "Windows Terminal",
            Self::Other => "Another terminal",
        }
    }
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Conhost => "conhost",
            Self::Voyager7 => "voyager7",
            Self::WindowsTerminal => "windows-terminal",
            Self::Other => "other",
        }
    }
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        [
            Self::Windows,
            Self::Conhost,
            Self::Voyager7,
            Self::WindowsTerminal,
        ]
        .into_iter()
        .find(|c| c.key() == key)
    }
}

/// Whether this Windows hands consoles to another terminal, with Windows
/// Terminal's test: Windows 11, or a Windows 10 whose Settings app has the
/// "Terminal" developer setting (`HKLM\SOFTWARE\Microsoft\SystemSettings\
/// SettingId\SystemSettings_Developer_Mode_Setting_DefaultTerminalApp`).
#[must_use]
pub fn supported(build: u32, settings_key: bool) -> bool {
    build >= 22000 || (build >= 17763 && settings_key)
}

/// The argument naming a received console: pipe ends and handles valid in the
/// process that reads it (`ITerminalHandoff3::EstablishPtyHandoff`).
pub const HANDOFF_PREFIX: &str = "--v7-handoff=";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Handoff {
    /// Our end of the console's input pipe (written).
    pub input: u64,
    /// Our end of the console's output pipe (read).
    pub output: u64,
    /// The pseudoconsole signal pipe (resize, clear, close).
    pub signal: u64,
    /// The `\Reference` handle that keeps the console session alive.
    pub reference: u64,
    /// The console host (`OpenConsole`) process.
    pub server: u64,
    /// The console application.
    pub client: u64,
}
impl Handoff {
    #[must_use]
    pub fn argument(&self) -> String {
        format!(
            "{HANDOFF_PREFIX}{:x},{:x},{:x},{:x},{:x},{:x}",
            self.input, self.output, self.signal, self.reference, self.server, self.client
        )
    }
    /// The value after [`HANDOFF_PREFIX`]; no handle may be zero.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let values: Vec<u64> = value
            .split(',')
            .map(|v| {
                v.bytes()
                    .all(|b| b.is_ascii_hexdigit())
                    .then(|| u64::from_str_radix(v, 16).ok())
                    .flatten()
                    .filter(|&v| v != 0)
            })
            .collect::<Option<_>>()?;
        let &[input, output, signal, reference, server, client] = values.as_slice() else {
            return None;
        };
        Some(Self {
            input,
            output,
            signal,
            reference,
            server,
            client,
        })
    }
}

/// The argument naming a console agent started by the default-terminal hook
/// (ADR 0015): its process id and, in that process's handle table, the event
/// to signal once adopted and the pipe ends this side takes.
pub const AGENT_PREFIX: &str = "--v7-agent=";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Agent {
    pub pid: u32,
    /// Signalled by the adopting Voyager7 once it holds the pipe ends.
    pub event: u64,
    /// The agent's input pipe, written by Voyager7.
    pub input: u64,
    /// The agent's output pipe, read by Voyager7.
    pub output: u64,
}
impl Agent {
    #[must_use]
    pub fn argument(&self) -> String {
        format!(
            "{AGENT_PREFIX}{:x},{:x},{:x},{:x}",
            self.pid, self.event, self.input, self.output
        )
    }
    /// The value after [`AGENT_PREFIX`]; no field may be zero.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let values: Vec<u64> = value
            .split(',')
            .map(|v| {
                (!v.is_empty() && v.len() <= 16 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                    .then(|| u64::from_str_radix(v, 16).ok())
                    .flatten()
                    .filter(|&v| v != 0)
            })
            .collect::<Option<_>>()?;
        let &[pid, event, input, output] = values.as_slice() else {
            return None;
        };
        Some(Self {
            pid: u32::try_from(pid).ok()?,
            event,
            input,
            output,
        })
    }
}

/// A console another process hands to Voyager7: Windows' handoff (ADR 0014)
/// or the hook's agent (ADR 0015). Its text form is the `--v7-handoff=` value,
/// or `agent,` and the `--v7-agent=` value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Console {
    Handoff(Handoff),
    Agent(Agent),
}
impl Console {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.strip_prefix("agent,") {
            Some(agent) => Agent::parse(agent).map(Self::Agent),
            None => Handoff::parse(text).map(Self::Handoff),
        }
    }
}

/// The `%%Startup` values as they were before Voyager7 became the default;
/// `None` is a value that did not exist.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Previous {
    pub console: Option<String>,
    pub terminal: Option<String>,
}
impl Previous {
    /// One registry string: a version line, then per value `!` (absent) or
    /// `=` and the value.
    #[must_use]
    pub fn encode(&self) -> String {
        let field = |v: &Option<String>| v.as_ref().map_or_else(|| "!".into(), |v| format!("={v}"));
        format!("v1\n{}\n{}", field(&self.console), field(&self.terminal))
    }
    #[must_use]
    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.split('\n');
        if lines.next()? != "v1" {
            return None;
        }
        let field = |line: &str| match line {
            "!" => Some(None),
            _ => line.strip_prefix('=').map(|v| Some(String::from(v))),
        };
        let console = field(lines.next()?)?;
        let terminal = field(lines.next()?)?;
        lines.next().is_none().then_some(Self { console, terminal })
    }
}

/// What an uninstall writes back: nothing unless Voyager7 is still the
/// default; then the remembered values, or "Let Windows decide".
#[must_use]
pub fn uninstall_restore(current: Choice, previous: Option<&Previous>) -> Option<Previous> {
    if current != Choice::Voyager7 {
        return None;
    }
    Some(previous.cloned().unwrap_or_else(|| Previous {
        console: Some(ZERO.braced()),
        terminal: Some(ZERO.braced()),
    }))
}

/// Windows Terminal's other channels: (console, terminal, name).
const CHANNELS: [(Guid, Guid, &str); 3] = [
    (
        guid(
            0x06ec_847c,
            0xc0a5,
            0x46b8,
            [0x92, 0xcb, 0x7c, 0x92, 0xf6, 0xe3, 0x5c, 0xd5],
        ),
        guid(
            0x8663_3f1f,
            0x6454,
            0x40ec,
            [0x89, 0xce, 0xda, 0x4e, 0xba, 0x97, 0x7e, 0xe2],
        ),
        "Windows Terminal Preview",
    ),
    (
        guid(
            0xa854_d02a,
            0xf2fe,
            0x44a5,
            [0xbb, 0x24, 0xd0, 0x3f, 0x4c, 0xf8, 0x30, 0xd4],
        ),
        guid(
            0x1706_609c,
            0xa4ce,
            0x4c0d,
            [0xb7, 0xd2, 0xc1, 0x9b, 0xf6, 0x63, 0x98, 0xa5],
        ),
        "Windows Terminal Canary",
    ),
    (
        guid(
            0x1f9f_2bf5,
            0x5bc3,
            0x4f17,
            [0xb0, 0xe6, 0x91, 0x24, 0x13, 0xf1, 0xf4, 0x51],
        ),
        guid(
            0x051f_34ee,
            0xc1fd,
            0x4b19,
            [0xaf, 0x75, 0x9b, 0xa5, 0x46, 0x48, 0x43, 0x4c],
        ),
        "Windows Terminal Dev",
    ),
];

/// The name of a stored pair as it really is: a choice's label, another
/// Windows Terminal channel, or `Other ({XXXXXXXX…}, {XXXXXXXX…})`.
#[must_use]
pub fn describe(console: Option<Guid>, terminal: Option<Guid>) -> String {
    let choice = Choice::of(console, terminal);
    if choice != Choice::Other {
        return choice.label().into();
    }
    let (Some(console), Some(terminal)) = (console, terminal) else {
        return choice.label().into();
    };
    if let Some((_, _, name)) = CHANNELS
        .iter()
        .find(|(c, t, _)| *c == console && *t == terminal)
    {
        return (*name).into();
    }
    format!(
        "Other ({{{:08X}…}}, {{{:08X}…}})",
        console.data1, terminal.data1
    )
}

/// Voyager7 had been chosen here (its remembered values exist only then), and
/// another app (Windows Terminal's Settings, Windows Settings) has changed the
/// pair since.
#[must_use]
pub fn changed_elsewhere(current: Choice, remembered: bool) -> bool {
    remembered && current != Choice::Voyager7
}

/// Which of Voyager7's per-user registrations the stored pair no longer uses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Unused {
    /// Voyager7's terminal class.
    pub terminal: bool,
    /// The bundled `OpenConsole` class and the handoff proxy.
    pub console: bool,
}
/// Voyager7's class is used while either value names it; the bundled
/// `OpenConsole` and proxy while the console value names the `OpenConsole` class and
/// no package (Windows Terminal) serves it.
#[must_use]
pub fn unused(console: Option<Guid>, terminal: Option<Guid>, openconsole_packaged: bool) -> Unused {
    Unused {
        terminal: console != Some(VOYAGER7) && terminal != Some(VOYAGER7),
        console: openconsole_packaged || console != Some(OPENCONSOLE),
    }
}
