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
