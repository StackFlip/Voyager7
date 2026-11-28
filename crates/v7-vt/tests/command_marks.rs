#![allow(clippy::unwrap_used)]
use v7_core::command_finish::Mark;
use v7_vt::Terminal;

fn marks(terminal: &mut Terminal) -> Vec<Mark> {
    let mut out = Vec::new();
    terminal.command_marks(|m| out.push(m));
    out
}

#[test]
fn osc_133_steps_arrive_in_order_with_exit_codes() {
    let mut t = Terminal::new(80, 24).unwrap();
    t.write(b"\x1b]133;A;redraw=0\x1b\\PS> \x1b]133;B\x07ls\r\n\x1b]133;C\x1b\\out\r\n");
    t.write(b"\x1b]133;D;2\x07\x1b]133;D\x1b\\\x1b]133;D;-1073741510\x07\x1b]133;P;k=i\x07");
    assert_eq!(
        marks(&mut t),
        [
            Mark::Prompt,
            Mark::Input,
            Mark::Output,
            Mark::End(Some(2)),
            Mark::End(None),
            Mark::End(Some(-1_073_741_510)),
            Mark::Prompt,
        ]
    );
    assert!(marks(&mut t).is_empty());
    // The text between the marks still prints.
    assert!(t.dump().unwrap().contains("[o]"));
}

#[test]
fn a_flood_keeps_the_newest_steps() {
    let mut t = Terminal::new(80, 24).unwrap();
    for _ in 0..40 {
        t.write(b"\x1b]133;C\x07");
    }
    t.write(b"\x1b]133;D;7\x07");
    let got = marks(&mut t);
    assert_eq!(got.len(), v7_vt::MARK_QUEUE);
    assert_eq!(got.last(), Some(&Mark::End(Some(7))));
}

#[test]
fn enter_marks_the_command_only_for_cmd_while_it_waits_for_input() {
    let mut t = Terminal::new(80, 24).unwrap();
    t.write(b"\x1b]133;A;redraw=0\x1b\\C:\\>\x1b]133;B\x1b\\");
    let _ = marks(&mut t);
    // Not a cmd session Voyager7 integrated: nothing.
    t.submit_line();
    assert!(marks(&mut t).is_empty());
    t.cmd_directory.enabled = true;
    t.submit_line();
    assert_eq!(marks(&mut t), [Mark::Output]);
    // Only once: the command runs now.
    t.submit_line();
    assert!(marks(&mut t).is_empty());
    t.write(b"\x1b]133;D\x1b\\\x1b]133;A;redraw=0\x1b\\C:\\>\x1b]133;B\x1b\\");
    t.submit_line();
    assert_eq!(
        marks(&mut t),
        [Mark::End(None), Mark::Prompt, Mark::Input, Mark::Output]
    );
    // The bundled ConPTY drops `A` and `B`: cmd's `D` alone ends its prompt.
    t.write(b"\x1b]133;D\x1b\\C:\\>");
    t.submit_line();
    assert_eq!(marks(&mut t), [Mark::End(None), Mark::Output]);
    // Not while the command's own output arrives.
    t.write(b"\x1b]133;P;k=i\x07");
    t.submit_line();
    assert_eq!(marks(&mut t), [Mark::Prompt]);
}

#[test]
fn bel_is_reported_once_per_ask() {
    let mut t = Terminal::new(80, 24).unwrap();
    assert!(!t.take_bell());
    t.write(b"a\x07b\x07");
    assert!(t.take_bell());
    assert!(!t.take_bell());
    // BEL ending an OSC is not a bell.
    t.write(b"\x1b]0;title\x07");
    assert!(!t.take_bell());
}

/// libghostty-vt clears a prompt on resize when the shell said it redraws
/// it (`redraw=1`, kept for the terminal's life). cmd and PowerShell never
/// redraw, so their marks say `redraw=0`, also after such a shell ran.
#[test]
fn a_resize_keeps_a_prompt_marked_redraw_0() {
    let prompt = |redraw: &[u8]| {
        let mut t = Terminal::new(40, 5).unwrap();
        t.write(b"\x1b]133;A;redraw=1\x1b\\$ \x1b]133;B\x1b\\exit\r\n\x1b]133;C\x1b\\\x1b]133;D;0\x1b\\");
        t.write(b"\x1b]133;A");
        t.write(redraw);
        t.write(b"\x1b\\C:\\>\x1b]133;B\x1b\\dir");
        t.resize(30, 5).unwrap();
        t.dump().unwrap().contains("[C]")
    };
    assert!(prompt(b";redraw=0"));
    assert!(!prompt(b""));
}
