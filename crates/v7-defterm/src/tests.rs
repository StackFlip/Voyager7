use super::flags::*;
use super::*;
use std::{string::String, vec::Vec};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

const EXPLORER: Call = Call {
    flags: 0,
    startup: 0,
    show: 0,
    caller_console: false,
};

#[test]
fn explorer_starting_a_program_is_a_candidate() {
    assert!(candidate(EXPLORER));
    // ShellExecute's usual startup: STARTF_USESHOWWINDOW with SW_SHOWNORMAL.
    assert!(candidate(Call {
        startup: STARTF_USESHOWWINDOW,
        show: 1,
        ..EXPLORER
    }));
    assert!(candidate(Call {
        startup: STARTF_USESHOWWINDOW,
        show: 3,
        flags: CREATE_UNICODE_ENVIRONMENT | CREATE_DEFAULT_ERROR_MODE,
        ..EXPLORER
    }));
}

#[test]
fn windows_7_shell_execute_starts_are_candidates() {
    // Seen from ShellExecuteExW on Windows 7 SP1: suspended, an attribute
    // list, a new console, a Unicode environment, the default error mode.
    assert!(candidate(Call {
        flags: 0x0408_0414,
        startup: STARTF_USESHOWWINDOW,
        show: 1,
        ..EXPLORER
    }));
    assert_eq!(
        agent_flags(0x0408_0414, true),
        0x0408_0404,
        "everything but CREATE_NEW_CONSOLE"
    );
}

#[test]
fn starts_without_a_new_console_window_are_left_alone() {
    for flags in [
        DETACHED_PROCESS,
        CREATE_NO_WINDOW,
        DEBUG_PROCESS,
        DEBUG_ONLY_THIS_PROCESS,
        CREATE_PROTECTED_PROCESS,
        CREATE_NEW_CONSOLE | CREATE_NO_WINDOW,
    ] {
        assert!(!candidate(Call { flags, ..EXPLORER }), "{flags:#x}");
    }
    // Hidden and minimized windows keep their console.
    for show in [0_u16, 2, 6, 7, 11] {
        let call = Call {
            startup: STARTF_USESHOWWINDOW,
            show,
            ..EXPLORER
        };
        assert!(!candidate(call), "SW {show}");
    }
    // A show command without STARTF_USESHOWWINDOW means nothing.
    assert!(candidate(Call {
        show: 0,
        ..EXPLORER
    }));
    // Redirected standard handles: the caller reads the program's output.
    assert!(!candidate(Call {
        startup: STARTF_USESTDHANDLES,
        ..EXPLORER
    }));
}

#[test]
fn a_caller_with_a_console_shares_it_unless_it_asks_for_a_new_one() {
    let console = Call {
        caller_console: true,
        ..EXPLORER
    };
    assert!(!candidate(console));
    assert!(candidate(Call {
        flags: CREATE_NEW_CONSOLE,
        ..console
    }));
}

#[test]
fn the_agent_keeps_only_environment_priority_error_mode_and_breakaway() {
    let caller = CREATE_UNICODE_ENVIRONMENT
        | 0x80 // HIGH_PRIORITY_CLASS
        | CREATE_DEFAULT_ERROR_MODE
        | CREATE_BREAKAWAY_FROM_JOB
        | CREATE_NEW_CONSOLE
        | 0x200; // CREATE_NEW_PROCESS_GROUP
    assert_eq!(
        agent_flags(caller, false),
        CREATE_UNICODE_ENVIRONMENT | 0x80 | CREATE_DEFAULT_ERROR_MODE | CREATE_BREAKAWAY_FROM_JOB
    );
}

#[test]
fn the_agent_keeps_the_extended_flag_only_with_an_attribute_list() {
    // A STARTUPINFOEX whose lpAttributeList is NULL: the agent gets a plain
    // STARTUPINFO, so the extended flag must go with it.
    let caller = EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NEW_CONSOLE;
    assert_eq!(agent_flags(caller, false), CREATE_SUSPENDED);
    assert_eq!(
        agent_flags(caller, true),
        EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED
    );
    // Without the flag there is no list to pass on, and nothing is added.
    assert_eq!(agent_flags(CREATE_SUSPENDED, true), CREATE_SUSPENDED);
    assert_eq!(agent_flags(CREATE_SUSPENDED, false), CREATE_SUSPENDED);
    // Every other kept flag is the same either way.
    for caller in [0x0408_0414_u32, 0x0108_c5f4, 0xffff_ffff] {
        assert_eq!(
            agent_flags(caller, false),
            agent_flags(caller, true) & !EXTENDED_STARTUPINFO_PRESENT
        );
    }
}

fn image(magic: u16, subsystem: u16) -> Vec<u8> {
    let mut bytes = std::vec![0_u8; 512];
    bytes[0..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x98..0x9a].copy_from_slice(&magic.to_le_bytes());
    bytes[0x98 + 68..0x98 + 70].copy_from_slice(&subsystem.to_le_bytes());
    bytes
}

#[test]
fn reads_the_subsystem_of_pe32_and_pe32_plus_images() {
    assert_eq!(subsystem(&image(0x20b, 3)), Some(3));
    assert_eq!(subsystem(&image(0x10b, 2)), Some(2));
    assert_eq!(subsystem(&image(0x107, 3)), None);
    assert_eq!(subsystem(b"MZ"), None);
    assert_eq!(subsystem(&[]), None);
    let mut truncated = image(0x20b, 3);
    truncated.truncate(0x98 + 60);
    assert_eq!(subsystem(&truncated), None);
    let mut far = image(0x20b, 3);
    far[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(subsystem(&far), None);
}

#[test]
fn takes_console_programs_but_not_voyager7_hosts_or_exclusions() {
    let none = wide("");
    assert!(takes(3, &wide(r"C:\Windows\system32\cmd.exe"), &none));
    assert!(!takes(2, &wide(r"C:\Windows\notepad.exe"), &none));
    for own in [
        r"C:\Program Files\Voyager7\voyager7.exe",
        r"C:\Program Files\Voyager7\VOYAGER7.COM",
        r"C:\Windows\system32\conhost.exe",
        r"D:\wt\OpenConsole.exe",
    ] {
        assert!(!takes(3, &wide(own), &none), "{own}");
    }
    let exclude = wide(" far.exe , Game.EXE|ssh.exe ");
    assert!(!takes(3, &wide(r"C:\Far\Far.exe"), &exclude));
    assert!(!takes(3, &wide(r"C:\games\game.exe"), &exclude));
    assert!(!takes(3, &wide("ssh.exe"), &exclude));
    assert!(takes(3, &wide(r"C:\x\far2.exe"), &exclude));
    assert!(takes(3, &wide(r"C:\x\cmd.exe"), &wide(",,")));
}

/// Microsoft's argument parsing (`CommandLineToArgvW` for arguments after the
/// first), to check that quoting round-trips.
fn parse(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while i < chars.len() && (quoted || chars[i] != ' ') {
            let mut slashes = 0;
            while i < chars.len() && chars[i] == '\\' {
                slashes += 1;
                i += 1;
            }
            if i < chars.len() && chars[i] == '"' {
                arg.extend(std::iter::repeat_n('\\', slashes / 2));
                if slashes % 2 == 1 {
                    arg.push('"');
                } else {
                    quoted = !quoted;
                }
                i += 1;
            } else {
                arg.extend(std::iter::repeat_n('\\', slashes));
                if i < chars.len() && (quoted || chars[i] != ' ') {
                    arg.push(chars[i]);
                    i += 1;
                }
            }
        }
        args.push(arg);
    }
    args
}

#[test]
fn the_agent_command_line_round_trips_any_program_command_line() {
    let commands = [
        r"C:\Windows\system32\cmd.exe",
        r#""C:\Program Files\Tool\tool.exe" /k "a b" c\"#,
        r#"C:\Windows\system32\cmd.exe /c ""C:\My Scripts\run.bat" arg""#,
        r"trailing\\",
        "",
    ];
    for command in commands {
        let mut output = [0_u16; 1024];
        let length = agent_command(
            &wide(r"C:\Program Files\Voyager7\voyager7.exe"),
            &wide(r"C:\Windows\system32\cmd.exe"),
            &wide(command),
            &wide(r#"--class=v7-test --config "C:\a b\config""#),
            &mut output,
        )
        .unwrap();
        assert_eq!(output[length - 1], 0);
        let line = String::from_utf16(&output[..length - 1]).unwrap();
        let args = parse(&line);
        assert_eq!(args[0], r"C:\Program Files\Voyager7\voyager7.exe", "{line}");
        assert_eq!(args[1], AGENT_SWITCH);
        assert_eq!(args[2], r"C:\Windows\system32\cmd.exe");
        assert_eq!(args[3], command, "{line}");
        assert_eq!(args[4..], ["--class=v7-test", "--config", r"C:\a b\config"]);
    }
}

#[test]
fn a_command_line_that_does_not_fit_is_refused() {
    let mut output = [0_u16; 16];
    assert_eq!(
        agent_command(&wide("v.exe"), &wide("c.exe"), &wide("x"), &[], &mut output),
        None
    );
    let mut exact = [0_u16; 64];
    assert!(agent_command(&wide("v"), &wide("c"), &wide("x"), &[], &mut exact).is_some());
}

#[test]
fn the_configuration_block_holds_terminated_strings() {
    let config = Config::new(r"C:\V7\voyager7.exe", "--class=t", "far.exe").unwrap();
    assert_eq!(config.version, Config::VERSION);
    assert_eq!(terminated(&config.exe), wide(r"C:\V7\voyager7.exe"));
    assert_eq!(terminated(&config.arguments), wide("--class=t"));
    assert_eq!(terminated(&config.exclude), wide("far.exe"));
    assert_eq!(config.bytes().len(), core::mem::size_of::<Config>());
    assert!(Config::new(&"x".repeat(520), "", "").is_none());
    assert!(Config::new(&"x".repeat(519), "", "").is_some());
    assert!(Config::new("a\0b", "", "").is_none());
}

#[test]
fn file_names_take_the_last_component() {
    assert_eq!(file_name(&wide(r"C:\a\b.exe")), wide("b.exe"));
    assert_eq!(file_name(&wide("c:/x/y.com")), wide("y.com"));
    assert_eq!(file_name(&wide("plain.exe")), wide("plain.exe"));
    assert_eq!(file_name(&wide(r"C:\dir\")), wide(""));
}
