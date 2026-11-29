use v7_core::default_terminal::{
    CONHOST, Choice, Guid, Handoff, OPENCONSOLE, Previous, Unused, VOYAGER7, WINDOWS_TERMINAL,
    ZERO, changed_elsewhere, describe, supported, uninstall_restore, unused,
};

#[test]
fn guids_round_trip_in_the_registry_spelling() {
    let text = "{7939EF47-5E38-46C9-B384-0AC7BDFA629C}";
    let guid = Guid::parse(text).expect("parses");
    assert_eq!(guid, VOYAGER7);
    assert_eq!(guid.braced(), text);
    // StringFromCLSID writes upper case; IIDFromString accepts either.
    assert_eq!(
        Guid::parse("{7939ef47-5e38-46c9-b384-0ac7bdfa629c}"),
        Some(VOYAGER7)
    );
    assert_eq!(ZERO.braced(), "{00000000-0000-0000-0000-000000000000}");
}

#[test]
fn malformed_guids_are_rejected() {
    for text in [
        "",
        "7939EF47-5E38-46C9-B384-0AC7BDFA629C",
        "{7939EF47-5E38-46C9-B384-0AC7BDFA629}",
        "{7939EF47-5E38-46C9-B384-0AC7BDFA629CC}",
        "{7939EF47+5E38-46C9-B384-0AC7BDFA629C}",
        "{7939EF4G-5E38-46C9-B384-0AC7BDFA629C}",
    ] {
        assert_eq!(Guid::parse(text), None, "{text}");
    }
}

#[test]
fn guid_bytes_match_the_com_memory_layout() {
    // IID_ITerminalHandoff3 6F23DA90-15C5-4203-9DB0-64E73F1B1B00 as it sits in a
    // binary: Data1..Data3 little endian, Data4 as written.
    let guid = Guid::parse("{6F23DA90-15C5-4203-9DB0-64E73F1B1B00}").expect("parses");
    assert_eq!(
        guid.bytes(),
        [
            0x90, 0xda, 0x23, 0x6f, 0xc5, 0x15, 0x03, 0x42, 0x9d, 0xb0, 0x64, 0xe7, 0x3f, 0x1b,
            0x1b, 0x00
        ]
    );
}

#[test]
fn pairs_map_to_choices_like_windows_terminal() {
    // DelegationConfig::s_GetDelegationPair: a missing or zero value on either
    // side is "Let Windows decide", conhost on either side is conhost.
    assert_eq!(Choice::of(None, None), Choice::Windows);
    assert_eq!(Choice::of(Some(ZERO), Some(ZERO)), Choice::Windows);
    assert_eq!(Choice::of(Some(OPENCONSOLE), None), Choice::Windows);
    assert_eq!(Choice::of(Some(OPENCONSOLE), Some(ZERO)), Choice::Windows);
    assert_eq!(Choice::of(Some(CONHOST), Some(CONHOST)), Choice::Conhost);
    assert_eq!(
        Choice::of(Some(OPENCONSOLE), Some(CONHOST)),
        Choice::Conhost
    );
    assert_eq!(
        Choice::of(Some(OPENCONSOLE), Some(WINDOWS_TERMINAL)),
        Choice::WindowsTerminal
    );
    assert_eq!(
        Choice::of(Some(OPENCONSOLE), Some(VOYAGER7)),
        Choice::Voyager7
    );
    let other = Guid::parse("{051F34EE-C1FD-4B19-AF75-9BA54648434C}").expect("parses");
    assert_eq!(Choice::of(Some(OPENCONSOLE), Some(other)), Choice::Other);
}

#[test]
fn every_named_choice_writes_the_pair_it_reads_back_as() {
    for choice in [
        Choice::Windows,
        Choice::Conhost,
        Choice::Voyager7,
        Choice::WindowsTerminal,
    ] {
        let (console, terminal) = choice.pair().expect("named choices have a pair");
        assert_eq!(Choice::of(Some(console), Some(terminal)), choice);
        assert_eq!(Choice::parse(choice.key()), Some(choice));
        assert!(!choice.label().is_empty());
    }
    assert_eq!(Choice::Other.pair(), None);
    assert_eq!(Choice::parse("other"), None);
    assert_eq!(Choice::Windows.label(), "Let Windows decide");
    assert_eq!(Choice::Conhost.label(), "Windows Console Host");
}

#[test]
fn delegation_is_offered_where_windows_terminal_offers_it() {
    // CascadiaSettings::IsDefaultTerminalAvailable: Windows 11, or a Windows 10
    // that carries the Settings app's "Terminal" entry (22H2 servicing).
    assert!(supported(22000, false));
    assert!(supported(19045, true));
    assert!(!supported(19045, false));
    assert!(!supported(17763, false));
    // Windows 7 has no console delegation at all.
    assert!(!supported(7601, false));
}

#[test]
fn handoff_handles_travel_as_one_argument() {
    let handoff = Handoff {
        input: 0x1a4,
        output: 0x1a8,
        signal: 0x2c,
        reference: 0x30,
        server: 0x34,
        client: 0xffff_ffff_0000_0038,
    };
    let argument = handoff.argument();
    assert!(argument.starts_with("--v7-handoff="), "{argument}");
    assert!(!argument.contains(' '));
    let value = argument.strip_prefix("--v7-handoff=").expect("prefix");
    assert_eq!(Handoff::parse(value), Some(handoff));
}

#[test]
fn malformed_handoffs_are_rejected() {
    for value in [
        "",
        "1,2,3,4,5",
        "1,2,3,4,5,6,7",
        "1,2,3,4,5,x",
        "0,2,3,4,5,6",
        "1,2,3,4,5,-6",
    ] {
        assert_eq!(Handoff::parse(value), None, "{value}");
    }
}

#[test]
fn uninstall_restores_only_while_voyager7_is_the_default() {
    let previous = Previous {
        console: Some("{00000000-0000-0000-0000-000000000000}".into()),
        terminal: None,
    };
    // Someone chose another terminal since: leave their choice alone.
    assert_eq!(
        uninstall_restore(Choice::WindowsTerminal, Some(&previous)),
        None
    );
    assert_eq!(uninstall_restore(Choice::Windows, None), None);
    // Voyager7 is the default: put back exactly what was there before.
    assert_eq!(
        uninstall_restore(Choice::Voyager7, Some(&previous)),
        Some(previous.clone())
    );
    // Nothing remembered (set by hand or a script): hand it back to Windows.
    assert_eq!(
        uninstall_restore(Choice::Voyager7, None),
        Some(Previous {
            console: Some(ZERO.braced()),
            terminal: Some(ZERO.braced()),
        })
    );
}

#[test]
fn previous_values_survive_a_round_trip_through_one_registry_string() {
    for previous in [
        Previous {
            console: None,
            terminal: None,
        },
        Previous {
            console: Some("{00000000-0000-0000-0000-000000000000}".into()),
            terminal: Some("{E12CFF52-A866-4C77-9A90-F570A7AA2C6B}".into()),
        },
        Previous {
            console: Some(String::new()),
            terminal: None,
        },
    ] {
        assert_eq!(Previous::decode(&previous.encode()), Some(previous));
    }
    assert_eq!(Previous::decode("garbage"), None);
}

#[test]
fn the_current_pair_is_named_as_it_really_is() {
    assert_eq!(describe(None, None), "Let Windows decide");
    assert_eq!(describe(Some(ZERO), Some(ZERO)), "Let Windows decide");
    assert_eq!(
        describe(Some(CONHOST), Some(CONHOST)),
        "Windows Console Host"
    );
    assert_eq!(describe(Some(OPENCONSOLE), Some(VOYAGER7)), "Voyager7");
    assert_eq!(
        describe(Some(OPENCONSOLE), Some(WINDOWS_TERMINAL)),
        "Windows Terminal"
    );
    // Windows Terminal's other channels (CConsoleHandoff.h, CTerminalHandoff.h).
    assert_eq!(
        describe(
            Guid::parse("{06EC847C-C0A5-46B8-92CB-7C92F6E35CD5}"),
            Guid::parse("{86633F1F-6454-40EC-89CE-DA4EBA977EE2}")
        ),
        "Windows Terminal Preview"
    );
    assert_eq!(
        describe(
            Guid::parse("{A854D02A-F2FE-44A5-BB24-D03F4CF830D4}"),
            Guid::parse("{1706609C-A4CE-4C0D-B7D2-C19BF66398A5}")
        ),
        "Windows Terminal Canary"
    );
    // An unknown pair shows its class ids, shortened to fit a drop-down.
    assert_eq!(
        describe(
            Some(OPENCONSOLE),
            Guid::parse("{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
        ),
        "Other ({2EACA947…}, {12345678…})"
    );
}

#[test]
fn another_app_changed_it_only_when_voyager7_had_been_chosen() {
    // The remembered values exist only while Voyager7 is the choice made here.
    assert!(changed_elsewhere(Choice::Windows, true));
    assert!(changed_elsewhere(Choice::WindowsTerminal, true));
    assert!(changed_elsewhere(Choice::Other, true));
    assert!(!changed_elsewhere(Choice::Voyager7, true));
    assert!(!changed_elsewhere(Choice::Windows, false));
    assert!(!changed_elsewhere(Choice::Voyager7, false));
}

#[test]
fn registrations_go_once_nothing_refers_to_them() {
    // Windows Terminal's Settings wrote zeros: nothing names either class.
    assert_eq!(
        unused(Some(ZERO), Some(ZERO), false),
        Unused {
            terminal: true,
            console: true
        }
    );
    // Windows Terminal's pair still hands consoles to OpenConsole's class: a
    // per-user OpenConsole is what serves it when no package does.
    assert_eq!(
        unused(Some(OPENCONSOLE), Some(WINDOWS_TERMINAL), false),
        Unused {
            terminal: true,
            console: false
        }
    );
    // ...unless Windows Terminal's package serves it.
    assert_eq!(
        unused(Some(OPENCONSOLE), Some(WINDOWS_TERMINAL), true),
        Unused {
            terminal: true,
            console: true
        }
    );
    // Voyager7 still named (as one side of a pair Windows reads as default).
    assert_eq!(
        unused(Some(ZERO), Some(VOYAGER7), true),
        Unused {
            terminal: false,
            console: true
        }
    );
}

#[test]
fn a_received_console_is_a_handoff_or_an_agent() {
    use v7_core::default_terminal::{Agent, Console};
    assert_eq!(
        Console::parse("agent,10,1,2,3"),
        Some(Console::Agent(Agent {
            pid: 16,
            event: 1,
            input: 2,
            output: 3
        }))
    );
    assert!(matches!(
        Console::parse("1,2,3,4,5,6"),
        Some(Console::Handoff(_))
    ));
    assert_eq!(Console::parse("agent,1,2,3"), None);
    assert_eq!(Console::parse("1,2,3,4"), None);
}

#[test]
fn an_agent_argument_round_trips_and_rejects_bad_values() {
    use v7_core::default_terminal::{AGENT_PREFIX, Agent};
    let agent = Agent {
        pid: 4242,
        event: 0x1c4,
        input: 0x1c8,
        output: 0x1cc,
    };
    let argument = agent.argument();
    assert_eq!(argument, "--v7-agent=1092,1c4,1c8,1cc");
    let value = argument.strip_prefix(AGENT_PREFIX).unwrap();
    assert_eq!(Agent::parse(value), Some(agent));
    for bad in [
        "",
        "1,2,3",
        "1,2,3,4,5",
        "0,2,3,4",
        "1,0,3,4",
        "1,2,,4",
        "1,2,3,x",
        "100000000,2,3,4",
        "1,2,3,11112222333344445",
    ] {
        assert_eq!(Agent::parse(bad), None, "{bad}");
    }
}
