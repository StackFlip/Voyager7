use v7_core::{
    bindings::{Action, Bindings},
    input::{Action as KeyAction, Event, Key},
};
fn event(key: Key, mods: u16) -> Event<'static> {
    Event {
        key,
        mods,
        action: KeyAction::Press,
        consumed_mods: 0,
        text: "",
        composing: false,
        ctrl_alt_text: false,
        unshifted: char::from_u32(u32::from(b'a') + key.code().saturating_sub(Key::A.code())),
    }
}
#[test]
fn defaults_rebind_unbind_reset() {
    let mut b = Bindings::default();
    assert_eq!(b.action(event(Key::COMMA, 2)), Some(Action::Settings));
    assert_eq!(b.action(event(Key::COMMA, 3)), Some(Action::Reload));
    assert_eq!(b.action(event(Key::I, 3)), Some(Action::Inspector));
    assert!(b.set("ctrl+comma=unbind"));
    assert_eq!(b.action(event(Key::COMMA, 2)), None);
    assert!(b.set("ctrl+o=open_config"));
    assert_eq!(b.action(event(Key::O, 2)), Some(Action::Open));
    assert!(!b.set("ctrl+o=made_up"));
    assert!(b.set(""));
    assert_eq!(b.action(event(Key::COMMA, 2)), Some(Action::Settings));
}

#[test]
fn grammar_unicode_physical_clear_and_menu() {
    let mut b = Bindings::default();
    assert!(b.set("clear"));
    assert_eq!(b.entries().count(), 0);
    assert!(b.set("ctrl+é=open_config"));
    let mut key = event(Key::E, 2);
    key.unshifted = Some('é');
    assert_eq!(b.action(key), Some(Action::Open));
    assert!(b.set("super+key_e=reload_config"));
    assert_eq!(b.action(event(Key::E, 8)), Some(Action::Reload));
    assert!(b.set("ctrl+shift+f12=inspector:toggle"));
    assert!(!b.set("ctrl+control+a=ignore"));
    assert!(!b.set("ctrl+madeup=ignore"));
    assert_eq!(
        b.menu_label("Reload configuration", Action::Reload),
        "Reload configuration\tSuper+Key_e"
    );
    assert_eq!(b.menu_label("Settings…", Action::Settings), "Settings…");
    assert!(b.set("ctrl+comma=reload_config"));
    assert_eq!(
        b.menu_label("Reload configuration", Action::Reload),
        "Reload configuration\tCtrl+,"
    );
}

#[test]
fn consumed_releases_survive_rebinding_and_modifier_changes() {
    let mut bindings = Bindings::default();
    let mut presses = v7_core::bindings::Presses::default();
    assert_eq!(
        presses.dispatch(&bindings, event(Key::COMMA, 2)),
        (true, Some(Action::Settings))
    );
    bindings.set("clear");
    let mut release = event(Key::COMMA, 0);
    release.action = KeyAction::Release;
    assert_eq!(presses.dispatch(&bindings, release), (true, None));
    assert_eq!(presses.dispatch(&bindings, event(Key::C, 2)), (false, None));
}

#[test]
fn physical_then_translated_then_unshifted_priority() {
    let mut b = Bindings::default();
    b.set("clear");
    b.set("shift+a=open_config");
    b.set("shift+A=reload_config");
    let mut key = event(Key::A, 1);
    key.text = "A";
    assert_eq!(b.action(key), Some(Action::Reload));
    b.set("shift+KeyA=ignore");
    assert_eq!(b.action(key), Some(Action::Ignore));
    b.set("clear");
    assert!(b.set("ctrl++=reload_config"));
    let mut plus = event(Key::EQUAL, 2);
    plus.text = "+";
    assert_eq!(b.action(plus), Some(Action::Reload));
    assert!(!b.set("ctrl+=ignore"));
    assert!(b.set("ctrl+==open_config"));
    plus.text = "=";
    assert_eq!(b.action(plus), Some(Action::Open));
    b.set("catch_all=ignore");
    assert_eq!(b.action(key), Some(Action::Ignore));
}

#[test]
fn tab_defaults_and_parameter_validation() {
    let mut bindings = Bindings::default();
    assert_eq!(bindings.action(event(Key::T, 3)), Some(Action::NewTab));
    assert_eq!(bindings.action(event(Key::W, 3)), Some(Action::CloseTab));
    assert_eq!(bindings.action(event(Key::TAB, 2)), Some(Action::NextTab));
    assert_eq!(
        bindings.action(event(Key::TAB, 3)),
        Some(Action::PreviousTab)
    );
    assert_eq!(
        bindings.action(event(Key::DIGIT_8, 4)),
        Some(Action::GotoTab(8))
    );
    assert!(bindings.set("alt+digit_9=last_tab"));
    assert_eq!(
        bindings.action(event(Key::DIGIT_9, 4)),
        Some(Action::LastTab)
    );
    assert!(bindings.set("ctrl+m=move_tab:-12"));
    assert_eq!(Action::parse("move_tab:-12"), Some(Action::MoveTab(-12)));
    assert_eq!(Action::MoveTab(-12).label(), "move_tab:-12");
    for invalid in [
        "goto_tab:0",
        "goto_tab:-1",
        "goto_tab:65536",
        "move_tab:32768",
        "move_tab:x",
    ] {
        assert_eq!(Action::parse(invalid), None);
    }
}

#[test]
fn ctrl_alt_comma_opens_config_and_typed_text_wins() {
    use v7_core::input::{Modifiers, Sides, Text, WindowsKey, translate};
    let mut b = Bindings::default();
    // Settings and Reload keep their chords; Ctrl+Alt+, opens the file.
    assert_eq!(b.action(event(Key::COMMA, 2)), Some(Action::Settings));
    assert_eq!(b.action(event(Key::COMMA, 3)), Some(Action::Reload));
    assert_eq!(b.action(event(Key::COMMA, 6)), Some(Action::Open));
    assert_eq!(
        b.menu_label("&Open Configuration", Action::Open),
        "&Open Configuration\tCtrl+Alt+,"
    );
    // A key as the platform reports it after TranslateMessage. AltGr arrives
    // as left Ctrl plus right Alt; `altgr` is set when the layout confirms the
    // text needs Ctrl+Alt.
    let key = |vk: u16, scan: u8, alt: Sides, altgr: bool, text: Text<'static>| WindowsKey {
        control_character: None,
        repeat_count: 1,
        virtual_key: vk,
        scan_code: scan,
        extended: false,
        action: KeyAction::Press,
        modifiers: Modifiers {
            ctrl: Sides::Left,
            alt,
            altgr,
            ..Modifiers::default()
        },
        text,
        unshifted: None,
    };
    let comma = |alt, text| key(0xbc, 0x33, alt, false, text);
    // German AltGr+, types nothing: the chord opens the configuration. So do
    // Ctrl+left Alt+, and left Ctrl+right Alt on US (no AltGr layer).
    assert_eq!(
        b.action(translate(comma(Sides::Right, Text::None))),
        Some(Action::Open)
    );
    assert_eq!(
        b.action(translate(comma(Sides::Left, Text::None))),
        Some(Action::Open)
    );
    // Czech AltGr+, types '<': text, no binding.
    let czech = translate(key(0xbc, 0x33, Sides::Right, true, Text::Committed("<")));
    assert_eq!((czech.text, czech.mods & 6), ("<", 0));
    assert_eq!(b.action(czech), None);
    // German AltGr+Q and its Ctrl+left Alt alias type '@'. No binding fires,
    // not even one on Ctrl+Alt+Q, the bare key or the character itself.
    b.set("ctrl+alt+q=new_tab");
    b.set("q=new_window");
    b.set("@=quit");
    let q = |alt, altgr| translate(key(0x51, 0x10, alt, altgr, Text::Committed("@")));
    for event in [q(Sides::Right, true), q(Sides::Left, false)] {
        assert_eq!(event.text, "@");
        assert!(event.ctrl_alt_text);
        assert_eq!(b.action(event), None);
    }
    // Without Ctrl+Alt the same text is an ordinary key: bindings apply.
    let mut plain = key(0x51, 0x10, Sides::None, false, Text::Committed("q"));
    plain.modifiers.ctrl = Sides::None;
    assert!(!translate(plain).ctrl_alt_text);
    assert_eq!(b.action(translate(plain)), Some(Action::NewWindow));
    // French AltGr dead key: composition, no binding.
    let dead = translate(key(0x37, 0x08, Sides::Right, false, Text::Preedit));
    assert_eq!(b.action(dead), None);
    // bépo AltGr+Space types '_' and some layouts a space or a no-break space:
    // all text.
    for text in ["_", " ", "\u{a0}"] {
        let space = translate(key(0x20, 0x39, Sides::Right, true, Text::Committed(text)));
        assert_eq!(b.action(space), None, "{text:?}");
    }
    // A C0 control result is not text: genuine Ctrl+Alt control chords stay.
    b.set("ctrl+alt+c=copy_to_clipboard");
    let mut control = key(0x43, 0x2e, Sides::Left, false, Text::Committed("\u{3}"));
    control.unshifted = Some('c');
    let control = translate(control);
    assert!(!control.ctrl_alt_text);
    assert_eq!(b.action(control), Some(Action::Copy));
}

#[test]
fn fresh_altgr_press_recovers_after_shortcut_loses_focus_before_keyup() {
    let bindings = Bindings::default();
    let mut presses = v7_core::bindings::Presses::default();
    // German Ctrl+Alt+, opens an editor; its key-up goes to that editor.
    assert_eq!(
        presses.dispatch(&bindings, event(Key::COMMA, 6)),
        (true, Some(Action::Open))
    );
    let mut text = event(Key::COMMA, 6);
    text.text = "<";
    text.ctrl_alt_text = true;
    // A repeat still belongs to the consumed press, even if the layout changes.
    text.action = KeyAction::Repeat;
    assert_eq!(presses.dispatch(&bindings, text), (true, None));
    // After returning to the terminal a new physical press starts a new sequence.
    text.action = KeyAction::Press;
    assert_eq!(presses.dispatch(&bindings, text), (false, None));
    text.action = KeyAction::Release;
    assert_eq!(presses.dispatch(&bindings, text), (false, None));
}

#[test]
fn ghostty_font_size_defaults_and_parameters() {
    let b = Bindings::default();
    let mut key = event(Key::EQUAL, 2);
    key.unshifted = Some('=');
    assert_eq!(b.action(key), Some(Action::IncreaseFontSize(100)));
    let mut key = event(Key::MINUS, 2);
    key.unshifted = Some('-');
    assert_eq!(b.action(key), Some(Action::DecreaseFontSize(100)));
    let mut key = event(Key::DIGIT_0, 2);
    key.unshifted = Some('0');
    assert_eq!(b.action(key), Some(Action::ResetFontSize));
    // A layout with an unshifted + key (German) uses ctrl+plus.
    let mut key = event(Key::BRACKET_RIGHT, 2);
    key.unshifted = Some('+');
    assert_eq!(b.action(key), Some(Action::IncreaseFontSize(100)));
    // Menus and the palette show Ghostty's Ctrl++, Ctrl+- and Ctrl+0.
    assert_eq!(
        b.menu_label("Increase Font Size", Action::IncreaseFontSize(100)),
        "Increase Font Size\tCtrl++"
    );
    assert_eq!(
        b.menu_label("Decrease Font Size", Action::DecreaseFontSize(100)),
        "Decrease Font Size\tCtrl+-"
    );
    assert_eq!(
        b.menu_label("Reset Font Size", Action::ResetFontSize),
        "Reset Font Size\tCtrl+0"
    );
    assert_eq!(
        Action::parse("increase_font_size:1.5"),
        Some(Action::IncreaseFontSize(150))
    );
    assert_eq!(
        Action::parse("decrease_font_size:0.25"),
        Some(Action::DecreaseFontSize(25))
    );
    assert_eq!(
        Action::parse("set_font_size:14.5"),
        Some(Action::SetFontSize(1450))
    );
    // Ghostty clamps a negative step to zero rather than rejecting it.
    assert_eq!(
        Action::parse("increase_font_size:-2"),
        Some(Action::IncreaseFontSize(0))
    );
    assert_eq!(
        Action::IncreaseFontSize(150).label(),
        "increase_font_size:1.5"
    );
    assert_eq!(Action::SetFontSize(1425).label(), "set_font_size:14.25");
    assert_eq!(
        Action::DecreaseFontSize(100).label(),
        "decrease_font_size:1"
    );
    for invalid in [
        "increase_font_size",
        "increase_font_size:",
        "increase_font_size:big",
        "set_font_size:nan",
        "reset_font_size:1",
        "decrease_font_size:inf",
    ] {
        assert_eq!(Action::parse(invalid), None, "{invalid}");
    }
}

#[test]
fn ghostty_scroll_selection_and_window_actions() {
    let b = Bindings::default();
    assert_eq!(b.action(event(Key::A, 3)), Some(Action::SelectAll));
    assert_eq!(b.action(event(Key::HOME, 1)), Some(Action::ScrollToTop));
    assert_eq!(b.action(event(Key::END, 1)), Some(Action::ScrollToBottom));
    assert_eq!(b.action(event(Key::PAGE_UP, 1)), Some(Action::ScrollPageUp));
    assert_eq!(
        b.action(event(Key::PAGE_DOWN, 1)),
        Some(Action::ScrollPageDown)
    );
    assert_eq!(
        b.action(event(Key::ARROW_UP, 3)),
        Some(Action::JumpToPrompt(-1))
    );
    assert_eq!(
        b.action(event(Key::ARROW_DOWN, 3)),
        Some(Action::JumpToPrompt(1))
    );
    assert_eq!(
        b.action(event(Key::ENTER, 2)),
        Some(Action::ToggleFullscreen)
    );
    assert_eq!(
        Action::parse("scroll_page_lines:-10"),
        Some(Action::ScrollPageLines(-10))
    );
    assert_eq!(
        Action::parse("scroll_page_fractional:-1.5"),
        Some(Action::ScrollPageFractional(-150))
    );
    assert_eq!(
        Action::ScrollPageFractional(-150).label(),
        "scroll_page_fractional:-1.5"
    );
    assert_eq!(
        Action::parse("scroll_to_row:42"),
        Some(Action::ScrollToRow(42))
    );
    assert_eq!(Action::parse("scroll_to_row:-1"), None);
    assert_eq!(Action::parse("close_tab:this"), Some(Action::CloseTab));
    assert_eq!(Action::parse("close_tab"), Some(Action::CloseTab));
    assert_eq!(
        Action::parse("close_tab:other"),
        Some(Action::CloseOtherTabs)
    );
    assert_eq!(
        Action::parse("close_tab:right"),
        Some(Action::CloseTabsRight)
    );
    assert_eq!(Action::parse("close_tab:left"), None);
    assert_eq!(Action::CloseOtherTabs.label(), "close_tab:other");
    assert_eq!(Action::parse("copy_to_clipboard:mixed"), Some(Action::Copy));
    assert_eq!(Action::parse("inspector:show"), Some(Action::InspectorShow));
    assert_eq!(
        Action::parse("goto_window:next"),
        Some(Action::GotoWindow(true))
    );
    assert_eq!(Action::parse("open_config:os_open"), Some(Action::Open));
    assert_eq!(
        Action::parse("toggle_mouse_reporting"),
        Some(Action::ToggleMouseReporting)
    );
    // A void action takes no parameter, and a parameter is required where
    // Ghostty has no default.
    assert_eq!(Action::parse("select_all:1"), None);
    assert_eq!(Action::parse("goto_tab"), None);
    assert_eq!(Action::parse("jump_to_prompt"), None);
}

#[test]
fn ghostty_write_file_actions() {
    use v7_core::bindings::{WriteFile, WriteFormat, WriteSource, WriteThen};
    let b = Bindings::default();
    let paste = Action::WriteFile(WriteFile {
        source: WriteSource::Screen,
        then: WriteThen::Paste,
        format: WriteFormat::Plain,
    });
    assert_eq!(b.action(event(Key::J, 3)), Some(paste));
    assert_eq!(Action::parse("write_screen_file:paste"), Some(paste));
    assert_eq!(paste.label(), "write_screen_file:paste,plain");
    assert_eq!(
        Action::parse("write_scrollback_file:open,html"),
        Some(Action::WriteFile(WriteFile {
            source: WriteSource::Scrollback,
            then: WriteThen::Open,
            format: WriteFormat::Html,
        }))
    );
    assert_eq!(Action::parse("write_selection_file:copy,rtf"), None);
    assert_eq!(Action::parse("write_screen_file"), None);
}

#[test]
fn text_csi_and_esc_actions_keep_their_bytes() {
    let mut b = Bindings::default();
    // Claude Code's /terminal-setup line for Ghostty.
    assert!(b.set("shift+enter=text:\\x1b\\r"));
    let action = b.action(event(Key::ENTER, 1)).unwrap();
    assert_eq!(b.text(action), Some(&b"\x1b\r"[..]));
    assert_eq!(b.action_label(action), "text:\\x1b\\r");
    // The first `=` not followed by `+` or `=` splits, so payloads keep `=`.
    assert!(b.set("ctrl+e=text:a=b\\n\\u{e9}\\t\\\\"));
    let action = b.action(event(Key::E, 2)).unwrap();
    assert_eq!(b.text(action), Some("a=b\né\t\\".as_bytes()));
    assert!(b.set("ctrl+k=csi:2J"));
    assert_eq!(
        b.text(b.action(event(Key::K, 2)).unwrap()),
        Some(&b"\x1b[2J"[..])
    );
    assert!(b.set("ctrl+l=esc:d"));
    assert_eq!(
        b.text(b.action(event(Key::L, 2)).unwrap()),
        Some(&b"\x1bd"[..])
    );
    // Rebinding the same payload reuses its slot; invalid escapes are rejected.
    assert!(b.set("ctrl+m=text:\\x1b\\r"));
    assert_eq!(b.action(event(Key::M, 2)), b.action(event(Key::ENTER, 1)));
    for invalid in [
        "ctrl+q=text:\\q",
        "ctrl+q=text:\\x1",
        "ctrl+q=text:\\u{}",
        "ctrl+q=text",
    ] {
        assert!(!b.set(invalid), "{invalid}");
    }
    assert!(Action::parse("text:\\q").is_none());
    assert!(b.set("clear"));
    assert_eq!(b.text(Action::Text(0)), None);
    // Existing `=` key triggers still parse.
    assert!(b.set("ctrl+==open_config"));
    let mut equal = event(Key::EQUAL, 2);
    equal.text = "=";
    assert_eq!(b.action(equal), Some(Action::Open));
}

#[test]
fn every_listed_action_round_trips_through_its_label() {
    for action in Action::ALL {
        assert_eq!(Action::parse(&action.label()), Some(*action), "{action:?}");
    }
}

#[test]
fn title_actions_parse_like_ghostty() {
    use v7_core::manual_title::TitleTarget;
    // Ghostty's void actions take no parameter.
    for (name, target) in [
        ("prompt_surface_title", TitleTarget::Surface),
        ("prompt_tab_title", TitleTarget::Tab),
        ("prompt_window_title", TitleTarget::Window),
    ] {
        assert_eq!(Action::parse(name), Some(Action::PromptTitle(target)));
        assert_eq!(Action::PromptTitle(target).label(), name);
        assert!(Action::parse(&format!("{name}:x")).is_none());
    }
    // `[]const u8` actions need the colon; the text after it is verbatim,
    // colons, `=` and spaces included, and may be empty.
    for name in ["set_surface_title", "set_tab_title", "set_window_title"] {
        assert!(Action::parse(name).is_none(), "{name}");
    }
    let mut b = Bindings::default();
    assert!(b.set("ctrl+shift+e=set_tab_title:Build: release=1 "));
    let tab = b.action(event(Key::E, 3)).unwrap();
    assert_eq!(tab, Action::SetTitle(TitleTarget::Tab, 0));
    assert_eq!(b.title(tab), Some("Build: release=1 "));
    assert_eq!(b.action_label(tab), "set_tab_title:Build: release=1 ");
    assert!(b.set("ctrl+shift+r=set_surface_title:"));
    let surface = b.action(event(Key::R, 3)).unwrap();
    assert!(matches!(surface, Action::SetTitle(TitleTarget::Surface, _)));
    assert_eq!(b.title(surface), Some(""));
    assert_eq!(b.action_label(surface), "set_surface_title:");
    assert!(b.set("ctrl+shift+w=set_window_title:Ünïcode ✓"));
    let window = b.action(event(Key::W, 3)).unwrap();
    assert!(matches!(window, Action::SetTitle(TitleTarget::Window, _)));
    assert_eq!(b.title(window), Some("Ünïcode ✓"));
    // Titles and text: payloads share the table without mixing.
    assert!(b.set("ctrl+shift+x=text:Build: release=1 "));
    let text = b.action(event(Key::X, 3)).unwrap();
    assert!(matches!(text, Action::Text(_)));
    assert_eq!(b.text(tab), None);
    assert_eq!(b.title(text), None);
    assert_eq!(b.text(text), Some(&b"Build: release=1 "[..]));
    assert!(b.set("ctrl+shift+e=prompt_tab_title"));
    assert_eq!(
        b.action(event(Key::E, 3)),
        Some(Action::PromptTitle(TitleTarget::Tab))
    );
    // Ghostty binds none of them by default.
    assert!(
        Bindings::default()
            .entries()
            .all(|(_, a)| !matches!(a, Action::PromptTitle(_) | Action::SetTitle(..)))
    );
}

#[test]
fn adjust_selection_parses_every_ghostty_direction() {
    use v7_core::bindings::Adjust;
    let names = [
        "left",
        "right",
        "up",
        "down",
        "page_up",
        "page_down",
        "home",
        "end",
        "beginning_of_line",
        "end_of_line",
    ];
    for (name, adjust) in names.iter().zip(Adjust::ALL) {
        let written = format!("adjust_selection:{name}");
        assert_eq!(
            Action::parse(&written),
            Some(Action::AdjustSelection(adjust))
        );
        assert_eq!(Action::AdjustSelection(adjust).label(), written);
    }
    for invalid in [
        "adjust_selection",
        "adjust_selection:",
        "adjust_selection:Left",
    ] {
        assert_eq!(Action::parse(invalid), None, "{invalid}");
    }
    // Void actions take no parameter.
    assert_eq!(
        Action::parse("copy_url_to_clipboard"),
        Some(Action::CopyUrl)
    );
    assert_eq!(
        Action::parse("move_tab_to_new_window"),
        Some(Action::MoveTabToNewWindow)
    );
    assert_eq!(Action::parse("copy_url_to_clipboard:x"), None);
    assert_eq!(Action::parse("move_tab_to_new_window:1"), None);
}

#[test]
fn shift_arrows_adjust_a_selection_only_when_there_is_one() {
    use v7_core::bindings::{Adjust, Presses};
    let b = Bindings::default();
    // Ghostty's defaults: performable Shift+arrows; Shift+Home/End/PgUp/PgDn
    // keep scrolling the viewport.
    let pairs = [
        (Key::ARROW_LEFT, Adjust::Left),
        (Key::ARROW_RIGHT, Adjust::Right),
        (Key::ARROW_UP, Adjust::Up),
        (Key::ARROW_DOWN, Adjust::Down),
    ];
    for (key, adjust) in pairs {
        assert_eq!(
            b.lookup(event(key, 1)),
            Some((Action::AdjustSelection(adjust), true))
        );
    }
    assert_eq!(b.action(event(Key::HOME, 1)), Some(Action::ScrollToTop));
    assert_eq!(
        b.lookup(event(Key::END, 1)),
        Some((Action::ScrollToBottom, false))
    );
    assert_eq!(b.action(event(Key::PAGE_UP, 1)), Some(Action::ScrollPageUp));
    let mut presses = Presses::default();
    // No selection: the press and its release belong to the terminal.
    assert_eq!(
        presses.dispatch_performable(&b, event(Key::ARROW_LEFT, 1), |_| false),
        (false, None)
    );
    let mut release = event(Key::ARROW_LEFT, 1);
    release.action = KeyAction::Release;
    assert_eq!(
        presses.dispatch_performable(&b, release, |_| false),
        (false, None)
    );
    // With one, Shift+Left is consumed through its release.
    assert_eq!(
        presses.dispatch_performable(&b, event(Key::ARROW_LEFT, 1), |a| {
            a == Action::AdjustSelection(Adjust::Left)
        }),
        (true, Some(Action::AdjustSelection(Adjust::Left)))
    );
    assert_eq!(
        presses.dispatch_performable(&b, release, |_| false),
        (true, None)
    );
    // A binding without the flag runs whatever the predicate says.
    assert_eq!(
        presses.dispatch_performable(&b, event(Key::HOME, 1), |_| false),
        (true, Some(Action::ScrollToTop))
    );
}

#[test]
fn performable_flag_grammar_listing_and_menus() {
    let mut b = Bindings::default();
    assert!(b.set("performable:ctrl+shift+u=copy_url_to_clipboard"));
    assert_eq!(b.lookup(event(Key::U, 3)), Some((Action::CopyUrl, true)));
    // The listing keeps the flag, so it reads back as the same binding.
    assert!(
        b.entries()
            .any(|e| e == ("performable:ctrl+shift+u", Action::CopyUrl))
    );
    assert!(b.entries().any(|e| e
        == (
            "performable:shift+arrow_left",
            Action::AdjustSelection(v7_core::bindings::Adjust::Left)
        )));
    // Menus show the keys without the flag.
    assert_eq!(
        b.menu_label("Copy URL", Action::CopyUrl),
        "Copy URL\tCtrl+Shift+U"
    );
    // Rebinding the trigger replaces the flag too.
    assert!(b.set("ctrl+shift+u=copy_url_to_clipboard"));
    assert_eq!(b.lookup(event(Key::U, 3)), Some((Action::CopyUrl, false)));
    assert!(b.set("performable:ctrl+shift+u=unbind"));
    assert_eq!(b.action(event(Key::U, 3)), None);
    // A repeated flag is invalid, as in Ghostty; `all:` and `unconsumed:`
    // are not supported yet and leave the table unchanged.
    for unsupported in [
        "performable:performable:ctrl+u=ignore",
        "unconsumed:ctrl+u=ignore",
        "global:global:ctrl+u=ignore",
        "global:catch_all=ignore",
        "all:ctrl+u=ignore",
        "performable:unconsumed:ctrl+u=ignore",
    ] {
        assert!(!b.set(unsupported), "{unsupported}");
    }
    assert_eq!(b.action(event(Key::U, 2)), None);
    // `physical:` stays part of the trigger after a flag.
    assert!(b.set("performable:ctrl+physical:u=move_tab_to_new_window"));
    assert_eq!(
        b.lookup(event(Key::U, 2)),
        Some((Action::MoveTabToNewWindow, true))
    );
    // Neither new action has a default binding (Ghostty binds none).
    assert!(
        Bindings::default()
            .entries()
            .all(|(_, a)| !matches!(a, Action::CopyUrl | Action::MoveTabToNewWindow))
    );
}

#[test]
fn ghostty_tab_defaults_are_performable() {
    let b = Bindings::default();
    let performable = |key, mods| b.lookup(event(key, mods)).map(|(_, p)| p);
    // Ctrl+Shift+Left/Right, Ctrl+PgUp/PgDn, Ctrl+Shift+PgUp/PgDn, Alt+1..9.
    for (key, mods) in [
        (Key::ARROW_LEFT, 3),
        (Key::ARROW_RIGHT, 3),
        (Key::PAGE_UP, 2),
        (Key::PAGE_DOWN, 2),
        (Key::PAGE_UP, 3),
        (Key::PAGE_DOWN, 3),
        (Key::DIGIT_1, 4),
        (Key::DIGIT_8, 4),
    ] {
        assert_eq!(performable(key, mods), Some(true), "{key:?} {mods}");
    }
    let mut nine = event(Key::DIGIT_9, 4);
    nine.text = "9";
    nine.unshifted = Some('9');
    assert_eq!(b.lookup(nine), Some((Action::LastTab, true)));
    // Not in Ghostty: Ctrl+Tab, Ctrl+Shift+Tab, new and close tab, and copy
    // and paste (an owner decision; see the README).
    for (key, mods) in [
        (Key::TAB, 2),
        (Key::TAB, 3),
        (Key::T, 3),
        (Key::W, 3),
        (Key::C, 3),
        (Key::V, 3),
    ] {
        assert_eq!(performable(key, mods), Some(false), "{key:?} {mods}");
    }
    // The menus keep showing the keys.
    let menu = v7_core::app_menu::filter(&b, false, "next tab");
    assert_eq!(menu[0].label, "Next Tab\tCtrl+PgDn");
}

#[test]
fn search_actions_parse_and_bind_like_ghostty() {
    for (name, action) in [
        ("start_search", Action::StartSearch),
        ("end_search", Action::EndSearch),
        ("search_selection", Action::SearchSelection),
        ("navigate_search:next", Action::NavigateSearch(true)),
        ("navigate_search:previous", Action::NavigateSearch(false)),
    ] {
        assert_eq!(Action::parse(name), Some(action), "{name}");
        assert_eq!(action.label(), name);
    }
    assert!(Action::parse("navigate_search").is_none());
    assert!(Action::parse("navigate_search:up").is_none());
    assert!(Action::parse("start_search:x").is_none());
    // `search:` keeps its text verbatim, even empty (which ends the search).
    assert!(Action::parse("search").is_none());
    let mut b = Bindings::default();
    assert!(b.set("ctrl+shift+e=search:Error: =1 "));
    let search = b.action(event(Key::E, 3)).unwrap();
    assert!(matches!(search, Action::Search(_)));
    assert_eq!(b.search_text(search), Some("Error: =1 "));
    assert_eq!(b.action_label(search), "search:Error: =1 ");
    assert_eq!(b.title(search), None);
    assert!(b.set("ctrl+shift+r=search:"));
    assert_eq!(b.search_text(b.action(event(Key::R, 3)).unwrap()), Some(""));
    // Ghostty's Linux and Windows defaults.
    let b = Bindings::default();
    assert_eq!(b.action(event(Key::F, 3)), Some(Action::StartSearch));
    assert_eq!(b.action(event(Key::ESCAPE, 0)), Some(Action::EndSearch));
    assert_eq!(b.shortcut(Action::StartSearch), Some("ctrl+shift+f"));
}

#[test]
fn escape_reaches_the_terminal_unless_a_search_can_end() {
    let b = Bindings::default();
    let mut presses = v7_core::bindings::Presses::default();
    let escape = event(Key::ESCAPE, 0);
    let mut release = escape;
    release.action = KeyAction::Release;
    // No search: Escape reaches the terminal, press and release.
    assert_eq!(
        presses.dispatch_performable(&b, escape, |_| false),
        (false, None)
    );
    assert_eq!(presses.dispatch(&b, release), (false, None));
    // A search to end: the binding consumes the press and its release.
    assert_eq!(
        presses.dispatch_performable(&b, escape, |a| a == Action::EndSearch),
        (true, Some(Action::EndSearch))
    );
    assert_eq!(presses.dispatch(&b, release), (true, None));
}

#[test]
fn split_actions_parse_like_ghostty() {
    use v7_core::split_tree::{Direction, Goto};
    // `new_split` defaults to `auto` (SplitDirection.default).
    assert_eq!(Action::parse("new_split"), Some(Action::NewSplit(None)));
    assert_eq!(
        Action::parse("new_split:auto"),
        Some(Action::NewSplit(None))
    );
    assert_eq!(Action::NewSplit(None).label(), "new_split:auto");
    for (name, direction) in [
        ("right", Direction::Right),
        ("down", Direction::Down),
        ("left", Direction::Left),
        ("up", Direction::Up),
    ] {
        let action = Action::NewSplit(Some(direction));
        assert_eq!(Action::parse(&format!("new_split:{name}")), Some(action));
        assert_eq!(action.label(), format!("new_split:{name}"));
        let goto = Action::GotoSplit(Goto::Direction(direction));
        assert_eq!(Action::parse(&format!("goto_split:{name}")), Some(goto));
        assert_eq!(goto.label(), format!("goto_split:{name}"));
        let resize = Action::ResizeSplit(direction, 10);
        assert_eq!(
            Action::parse(&format!("resize_split:{name},10")),
            Some(resize)
        );
        assert_eq!(resize.label(), format!("resize_split:{name},10"));
    }
    assert!(Action::parse("new_split:sideways").is_none());
    assert_eq!(
        Action::parse("goto_split:previous"),
        Some(Action::GotoSplit(Goto::Previous))
    );
    assert_eq!(
        Action::parse("goto_split:next"),
        Some(Action::GotoSplit(Goto::Next))
    );
    // Ghostty keeps `top` and `bottom` for compatibility.
    assert_eq!(
        Action::parse("goto_split:top"),
        Some(Action::GotoSplit(Goto::Direction(Direction::Up)))
    );
    assert_eq!(
        Action::parse("goto_split:bottom"),
        Some(Action::GotoSplit(Goto::Direction(Direction::Down)))
    );
    assert!(Action::parse("goto_split").is_none());
    assert!(Action::parse("goto_split:green").is_none());
    // `resize_split` needs exactly a direction and a u16 amount.
    for bad in [
        "resize_split",
        "resize_split:up",
        "resize_split:up,10,12",
        "resize_split:up,four",
        "resize_split:up,70000",
        "resize_split:auto,10",
    ] {
        assert!(Action::parse(bad).is_none(), "{bad}");
    }
    for (name, action) in [
        ("toggle_split_zoom", Action::ToggleSplitZoom),
        ("equalize_splits", Action::EqualizeSplits),
        ("close_surface", Action::CloseSurface),
    ] {
        assert_eq!(Action::parse(name), Some(action));
        assert_eq!(action.label(), name);
        assert!(Action::parse(&format!("{name}:x")).is_none());
    }
}

#[test]
fn ghostty_linux_split_defaults() {
    use v7_core::split_tree::{Direction, Goto};
    let b = Bindings::default();
    // Ctrl = 2, Shift = 1, Alt = 4, Super = 8.
    assert_eq!(
        b.action(event(Key::O, 3)),
        Some(Action::NewSplit(Some(Direction::Right)))
    );
    assert_eq!(
        b.action(event(Key::E, 3)),
        Some(Action::NewSplit(Some(Direction::Down)))
    );
    for (key, direction) in [
        (Key::ARROW_UP, Direction::Up),
        (Key::ARROW_DOWN, Direction::Down),
        (Key::ARROW_LEFT, Direction::Left),
        (Key::ARROW_RIGHT, Direction::Right),
    ] {
        assert_eq!(
            b.action(event(key, 6)),
            Some(Action::GotoSplit(Goto::Direction(direction)))
        );
        assert_eq!(
            b.action(event(key, 11)),
            Some(Action::ResizeSplit(direction, 10))
        );
    }
    for (key, ch, goto) in [
        (Key::BRACKET_LEFT, '[', Goto::Previous),
        (Key::BRACKET_RIGHT, ']', Goto::Next),
    ] {
        let mut press = event(key, 10);
        press.unshifted = Some(ch);
        assert_eq!(b.action(press), Some(Action::GotoSplit(goto)));
    }
    assert_eq!(
        b.action(event(Key::ENTER, 3)),
        Some(Action::ToggleSplitZoom)
    );
    // Ghostty overwrites its own Ctrl+Shift+W close_surface with close_tab.
    assert_eq!(b.action(event(Key::W, 3)), Some(Action::CloseTab));
    // goto_split and resize_split are `performable:` in Ghostty; new_split
    // and toggle_split_zoom are not.
    let performable = |key, mods| b.lookup(event(key, mods)).map(|(_, p)| p);
    assert_eq!(performable(Key::ARROW_UP, 6), Some(true));
    assert_eq!(performable(Key::ARROW_UP, 11), Some(true));
    assert_eq!(performable(Key::O, 3), Some(false));
    assert_eq!(performable(Key::ENTER, 3), Some(false));
}

#[test]
fn windows_terminal_resize_split_defaults() {
    use v7_core::split_tree::Direction;
    let b = Bindings::default();
    // Alt+Shift (4 + 1) + arrows: Windows Terminal's resize keys, added to
    // Ghostty's Super+Ctrl+Shift ones, which stay.
    for (key, direction) in [
        (Key::ARROW_UP, Direction::Up),
        (Key::ARROW_DOWN, Direction::Down),
        (Key::ARROW_LEFT, Direction::Left),
        (Key::ARROW_RIGHT, Direction::Right),
    ] {
        assert_eq!(
            b.lookup(event(key, 5)),
            Some((Action::ResizeSplit(direction, 10), true))
        );
        assert_eq!(
            b.action(event(key, 11)),
            Some(Action::ResizeSplit(direction, 10))
        );
        // Shift alone still adjusts a selection.
        assert_eq!(
            b.lookup(event(key, 1)).map(|(a, _)| a.label()),
            Some(alloc_label(direction))
        );
    }
    // `+list-keybinds` lists them.
    assert!(b.entries().any(|(t, a)| t.contains("alt+shift+arrow_left")
        && a == Action::ResizeSplit(Direction::Left, 10)));
}

fn alloc_label(direction: v7_core::split_tree::Direction) -> String {
    use v7_core::split_tree::Direction;
    let name = match direction {
        Direction::Up => "up",
        Direction::Down => "down",
        Direction::Left => "left",
        Direction::Right => "right",
    };
    format!("adjust_selection:{name}")
}

#[test]
fn profile_keys_are_windows_terminals_and_performable() {
    let mut b = Bindings::default();
    // Ctrl+Shift+digit by its physical key, whatever Shift+digit types.
    let mut key = event(Key::DIGIT_1, 3);
    key.text = "!";
    key.unshifted = Some('1');
    assert_eq!(b.lookup(key), Some((Action::NewTabProfile(1), true)));
    assert_eq!(
        b.action(event(Key::DIGIT_9, 3)),
        Some(Action::NewTabProfile(9))
    );
    let mut zero = event(Key::DIGIT_0, 3);
    zero.unshifted = Some('0');
    assert_eq!(b.action(zero), None);
    assert_eq!(
        b.menu_label("Git Bash", Action::NewTabProfile(2)),
        "Git Bash\tCtrl+Shift+2"
    );
    for (name, action) in [
        ("v7_new_tab_profile:3", Action::NewTabProfile(3)),
        ("v7_new_split_profile:1", Action::NewSplitProfile(1)),
        ("v7_new_window_profile:12", Action::NewWindowProfile(12)),
    ] {
        assert_eq!(Action::parse(name), Some(action));
        assert_eq!(action.label(), name);
    }
    for invalid in [
        "v7_new_tab_profile",
        "v7_new_tab_profile:0",
        "v7_new_tab_profile:x",
        "v7_new_split_profile:-1",
    ] {
        assert_eq!(Action::parse(invalid), None, "{invalid}");
    }
    let mut space = event(Key::SPACE, 3);
    space.unshifted = Some(' ');
    assert_eq!(b.lookup(space), Some((Action::ProfileMenu, true)));
    assert_eq!(
        b.menu_label("Profiles", Action::ProfileMenu),
        "Profiles\tCtrl+Shift+Space"
    );
    assert!(b.set("ctrl+shift+digit_1=unbind"));
    assert_ne!(b.action(key), Some(Action::NewTabProfile(1)));
    assert!(b.set("alt+shift+t=v7_new_split_profile:2"));
    assert_eq!(b.action(event(Key::T, 5)), Some(Action::NewSplitProfile(2)));
}

#[test]
fn ghostty_copy_formats_and_mark_mode_parse() {
    use v7_core::bindings::CopyFormat;
    // `mixed` adds HTML and RTF to the plain text.
    for (name, format) in [
        ("plain", CopyFormat::Plain),
        ("vt", CopyFormat::Vt),
        ("html", CopyFormat::Html),
    ] {
        let action = Action::parse(&format!("copy_to_clipboard:{name}"));
        assert_eq!(action, Some(Action::CopyAs(format)));
        assert_eq!(action.unwrap().label(), format!("copy_to_clipboard:{name}"));
        assert_eq!(action.unwrap().copy_format(), Some(format));
    }
    assert_eq!(Action::Copy.copy_format(), None);
    assert_eq!(Action::parse("copy_to_clipboard:rtf"), None);
    assert_eq!(Action::parse("v7_toggle_mark_mode"), Some(Action::MarkMode));
}

#[test]
fn global_bindings_are_listed_for_registration() {
    use v7_core::bindings::GlobalKey;
    let mut b = Bindings::default();
    assert_eq!(b.globals().count(), 0);
    assert!(b.set("global:ctrl+alt+shift+f12=toggle_quick_terminal"));
    assert!(b.set("global:performable:super+backquote=new_window"));
    assert!(b.set("global:ctrl+alt+t=toggle_quick_terminal"));
    let globals: Vec<_> = b.globals().collect();
    assert_eq!(
        globals,
        [
            (
                GlobalKey::Physical(Key::F12),
                7,
                Action::ToggleQuickTerminal,
                "global:ctrl+alt+shift+f12"
            ),
            (
                GlobalKey::Physical(Key::BACKQUOTE),
                8,
                Action::NewWindow,
                "global:performable:super+backquote"
            ),
            (
                GlobalKey::Unicode('t'),
                6,
                Action::ToggleQuickTerminal,
                "global:ctrl+alt+t"
            ),
        ]
    );
    // One binding per trigger whatever the flags: the later one wins.
    assert!(b.set("ctrl+alt+t=new_tab"));
    assert_eq!(b.globals().count(), 2);
    // The global binding still acts inside a window and lists as written.
    assert_eq!(
        b.action(event(Key::F12, 7)),
        Some(Action::ToggleQuickTerminal)
    );
    assert!(
        b.entries()
            .any(|(t, a)| t == "global:ctrl+alt+shift+f12" && a == Action::ToggleQuickTerminal)
    );
    assert_eq!(
        Action::parse("toggle_quick_terminal"),
        Some(Action::ToggleQuickTerminal)
    );
    assert_eq!(Action::ToggleQuickTerminal.label(), "toggle_quick_terminal");
    assert!(Action::ALL.contains(&Action::ToggleQuickTerminal));
}
