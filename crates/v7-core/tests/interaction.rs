use v7_core::interaction::Interaction;
#[test]
fn defaults_reset_and_values() {
    let mut c = Interaction::default();
    assert!(c.clear_typing && !c.clear_copy && c.reporting && c.trim);
    assert!(c.set("mouse-scroll-multiplier", "precision:0.5,discrete:4"));
    assert_eq!((c.precision, c.discrete), (0.5, 4.0));
    assert!(c.set("mouse-scroll-multiplier", ""));
    assert_eq!((c.precision, c.discrete), (1.0, 3.0));
    assert!(c.set("copy-on-select", "primary"));
    assert!(!c.copy_select);
    assert!(c.set("copy-on-select", "true"));
    assert!(c.copy_select);
    assert!(!c.set("mouse-reporting", "invalid"));
}
#[test]
fn unsafe_paste_and_bracket_injection() {
    let mut c = Interaction::default();
    assert!(c.unsafe_paste(b"a\nb", false));
    assert!(!c.unsafe_paste(b"a\nb", true));
    assert!(c.unsafe_paste(b"\x1b[201~command", true));
    assert!(c.set("clipboard-paste-protection", "false"));
    assert!(!c.unsafe_paste(b"a\nb", false));
}
#[test]
fn boundary_escapes_and_clipboard_policy() {
    let mut c = Interaction::default();
    assert!(c.set("selection-word-chars", r#"\t '\"│`|;,()[]{}<>$"#));
    assert!(c.boundaries.contains('\t'));
    assert!(!c.boundaries.contains(':'));
    assert!(c.set("clipboard-read", "deny"));
    assert_eq!(c.clipboard_read, "deny");
    assert!(c.set("clipboard-write-limit-bytes", "unlimited"));
    assert_eq!(c.clipboard_limit, usize::MAX);
    assert!(c.set("clipboard-write-limit-bytes", ""));
    assert_eq!(c.clipboard_limit, 64 * 1024 * 1024);
}
#[test]
fn modifiers_do_not_clear_selection_even_when_key_protocol_reports_them() {
    use v7_core::input::{Action, Event, Key};
    let mut event = Event {
        key: Key::CONTROL_LEFT,
        action: Action::Press,
        mods: 2,
        consumed_mods: 0,
        text: "",
        composing: false,
        unshifted: None,
        ctrl_alt_text: false,
    };
    assert!(!event.is_typing(true));
    event.key = Key::C;
    assert!(event.is_typing(true));
    event.action = Action::Release;
    assert!(!event.is_typing(true));
    event.composing = true;
    assert!(event.is_typing(false));
    // Win32 input mode reports the Shift up after Shift+PgUp; it must not
    // count as typing (that would scroll the view back to the bottom).
    event.composing = false;
    event.key = Key::SHIFT_LEFT;
    event.mods = 0;
    assert!(!event.is_typing(true));
}
#[test]
fn ghostty_boolean_aliases_and_integer_limit_radices() {
    let mut c = Interaction::default();
    for v in ["1", "t", "T", "true"] {
        assert!(c.set("mouse-reporting", v));
        assert!(c.reporting);
    }
    for v in ["0", "f", "F", "false"] {
        assert!(c.set("mouse-reporting", v));
        assert!(!c.reporting);
    }
    for (v, expected) in [
        ("0x400_0000", 64 * 1024 * 1024),
        ("+0B100", 4),
        ("0o10", 8),
        ("-0", 0),
    ] {
        assert!(c.set("clipboard-write-limit-bytes", v));
        assert_eq!(c.clipboard_limit, expected);
    }
    for v in ["-1", "_1", "1_", "0x"] {
        assert!(!c.set("clipboard-write-limit-bytes", v));
    }
}
#[test]
fn quoted_scroll_struct_values_and_invalid_unicode_escape() {
    let mut c = Interaction::default();
    assert!(c.set("mouse-scroll-multiplier", r#"precision:"\x32",discrete:4"#));
    assert_eq!((c.precision, c.discrete), (2.0, 4.0));
    assert!(!c.set("selection-word-chars", r"\u{}"));
}

#[test]
fn only_standard_clipboard_copy_on_select_toasts() {
    let mut c = v7_core::interaction::Interaction::default();
    for (value, copies, toasts) in [
        ("clipboard", true, true),
        ("both", true, true),
        // Ghostty's true is the selection clipboard: no toast there.
        ("true", true, false),
        ("primary", false, false),
        ("false", false, false),
        ("", false, false),
    ] {
        assert!(c.set("copy-on-select", value), "{value}");
        assert_eq!(c.copy_select, copies, "{value}");
        assert_eq!(c.copy_select_standard, toasts, "{value}");
    }
    assert!(!c.set("copy-on-select", "bogus"));
}
#[test]
fn paste_confirmation_matches_ghostty_and_previews_the_text() {
    use v7_core::interaction::{PASTE_WARNING_TITLE, paste_confirmation};
    assert_eq!(PASTE_WARNING_TITLE, "Warning: Potentially Unsafe Paste");
    let text = b"export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus\r\nagy\n";
    assert_eq!(
        paste_confirmation(text),
        "Pasting this text into the terminal may be dangerous as it looks like some \
         commands may be executed.\n\n\
         export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus\n\
         agy\n\n\
         Paste it anyway?"
    );
}
#[test]
fn paste_confirmation_bounds_and_shows_controls() {
    use v7_core::interaction::paste_confirmation;
    // Controls are visible (an injected bracket end, a NUL); tabs become spaces;
    // invalid UTF-8 is a replacement character.
    let message = paste_confirmation(b"a\tb\x1b[201~\0\xff\n");
    assert!(
        message.contains("\n\na    b^[[201~^@\u{fffd}\n\nPaste"),
        "{message:?}"
    );
    // At most 12 lines of at most 100 characters, then a count of the rest.
    let long = "x".repeat(150);
    let many = (0..20)
        .map(|_| long.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let message = paste_confirmation(many.as_bytes());
    let preview: Vec<&str> = message.split("\n\n").nth(1).unwrap().lines().collect();
    assert_eq!(preview.len(), 13);
    assert_eq!(preview[0], format!("{}…", "x".repeat(100)));
    assert_eq!(preview[12], "(8 more lines)");
}
#[test]
fn single_line_paste_trim_drops_only_the_trailing_line_break() {
    use v7_core::interaction::{PASTE_TRIM, trim_single_line};
    let mut c = Interaction::default();
    assert!(c.paste_trim);
    assert!(c.set(PASTE_TRIM, "false"));
    assert!(!c.paste_trim);
    assert!(c.set(PASTE_TRIM, ""));
    assert!(c.paste_trim);
    assert!(!c.set(PASTE_TRIM, "maybe"));
    for (text, pasted) in [
        (&b"git status\r\n"[..], &b"git status"[..]),
        (b"git status\n", b"git status"),
        (b"git status\r", b"git status"),
        (b"ls -la  \r\n", b"ls -la  "),
        (b"echo hi\n\n", b"echo hi"),
        (b"  indented\r\n  ", b"  indented"),
        (b"no break", b"no break"),
        (b"no break  ", b"no break  "),
        (b"two\nlines\n", b"two\nlines\n"),
        (b"two\r\nlines", b"two\r\nlines"),
        (b"\r\n", b"\r\n"),
        (b"", b""),
    ] {
        assert_eq!(trim_single_line(text), pasted, "{text:?}");
    }
}
#[test]
fn a_trimmed_single_line_needs_no_paste_confirmation() {
    use v7_core::interaction::trim_single_line;
    let c = Interaction::default();
    assert!(c.unsafe_paste(b"rm -rf build\n", false));
    assert!(!c.unsafe_paste(trim_single_line(b"rm -rf build\n"), false));
    // Two lines stay protected, trimmed or not.
    assert!(c.unsafe_paste(trim_single_line(b"cd /\nrm -rf build\n"), false));
    // Bracketed paste: the break would only be inserted, but it is dropped too.
    assert_eq!(trim_single_line(b"make\n"), b"make");
}
