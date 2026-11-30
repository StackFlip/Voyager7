use v7_core::confirm_close::{Process, Target, busy_process, needs_confirm, running};
use v7_core::window_config::ConfirmClose;

fn p(id: u32, parent: u32, name: &str) -> Process<'_> {
    Process { id, parent, name }
}

#[test]
fn an_idle_shell_is_not_busy() {
    let tree = [p(10, 1, "cmd.exe"), p(11, 99, "notepad.exe")];
    assert_eq!(busy_process(&tree, 10, 0), None);
    // A console host under the shell is not a program it runs.
    let tree = [p(10, 1, "pwsh.exe"), p(12, 10, "OpenConsole.exe")];
    assert_eq!(busy_process(&tree, 10, 0), None);
}

#[test]
fn a_child_or_a_non_shell_program_is_busy() {
    let tree = [p(10, 1, "CMD.EXE"), p(11, 10, "ping.exe")];
    assert_eq!(busy_process(&tree, 10, 0).as_deref(), Some("ping.exe"));
    // A grandchild under a console host still counts.
    let tree = [
        p(10, 1, "cmd.exe"),
        p(12, 10, "conhost.exe"),
        p(13, 12, "vim.exe"),
    ];
    assert_eq!(busy_process(&tree, 10, 0).as_deref(), Some("vim.exe"));
    // `-e ssh host`: the program itself is not a shell.
    let tree = [p(10, 1, "ssh.exe")];
    assert_eq!(busy_process(&tree, 10, 0).as_deref(), Some("ssh.exe"));
}

#[test]
fn the_windows_7_agent_puts_the_shell_one_level_down() {
    let tree = [p(5, 1, "voyager7.exe"), p(10, 5, "cmd.exe")];
    assert_eq!(busy_process(&tree, 5, 1), None);
    let tree = [
        p(5, 1, "voyager7.exe"),
        p(10, 5, "cmd.exe"),
        p(11, 10, "far.exe"),
    ];
    assert_eq!(busy_process(&tree, 5, 1).as_deref(), Some("far.exe"));
    // The shell has gone: nothing to ask about.
    assert_eq!(busy_process(&[p(5, 1, "voyager7.exe")], 5, 1), None);
    assert_eq!(busy_process(&[], 5, 0), None);
}

#[test]
fn a_parent_cycle_ends() {
    // A reused process id can make a snapshot's parents loop.
    let tree = [p(10, 11, "cmd.exe"), p(11, 10, "conhost.exe")];
    assert_eq!(busy_process(&tree, 10, 0), None);
    let tree = [p(10, 10, "cmd.exe")];
    assert_eq!(busy_process(&tree, 10, 0), None);
}

#[test]
fn ghostty_decides_from_the_prompt_then_the_tree() {
    let idle = || None;
    let ping = || Some(Some(String::from("ping.exe")));
    let unknown = || Some(None);
    // The program has exited: never asked.
    assert_eq!(needs_confirm(ConfirmClose::Always, true, None, ping), None);
    assert_eq!(
        needs_confirm(ConfirmClose::False, false, Some(false), ping),
        None
    );
    assert_eq!(
        needs_confirm(ConfirmClose::Always, false, Some(true), idle).as_deref(),
        Some("")
    );
    // Shell integration wins where it has spoken.
    assert_eq!(
        needs_confirm(ConfirmClose::True, false, Some(true), ping),
        None
    );
    assert_eq!(
        needs_confirm(ConfirmClose::True, false, Some(false), idle).as_deref(),
        Some("")
    );
    assert_eq!(
        needs_confirm(ConfirmClose::True, false, Some(false), ping).as_deref(),
        Some("ping.exe")
    );
    // Else the process tree.
    assert_eq!(needs_confirm(ConfirmClose::True, false, None, idle), None);
    assert_eq!(
        needs_confirm(ConfirmClose::True, false, None, ping).as_deref(),
        Some("ping.exe")
    );
    assert_eq!(
        needs_confirm(ConfirmClose::True, false, None, unknown).as_deref(),
        Some("")
    );
}

#[test]
fn dialog_text_is_ghosttys() {
    assert_eq!(Target::Tab.heading(), "Close Tab?");
    assert_eq!(
        Target::Window.body(),
        "All terminal sessions in this window will be terminated."
    );
    assert_eq!(Target::App.heading(), "Quit Voyager7?");
    assert_eq!(running("ping.exe", 0), "Running: ping.exe");
    assert_eq!(running("ping.exe", 2), "Running: ping.exe and 2 more");
    assert_eq!(running("", 3), "");
}
