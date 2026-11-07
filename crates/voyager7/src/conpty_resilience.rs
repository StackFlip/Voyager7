//! Headless inbox-ConPTY diagnostics, invoked by the VM smoke entry point.
use crate::platform;
use alloc::{format, string::String};
use v7_backend_conpty::ConPty;
use v7_vt::Terminal;

#[path = "conpty_experiment.rs"]
mod experiment;
pub fn run() -> Result<(), ()> {
    if platform::arguments()
        .iter()
        .any(|a| a == "--tui-experiment")
    {
        if !platform::arguments()
            .iter()
            .any(|a| a == "--v7-conpty=system")
        {
            native_input()?;
        }
        return experiment::run();
    }
    for flags in [0, 2, 4, 6] {
        probe_flags(flags)?;
    }
    protocols()?;
    powershell()?;
    live_numbered()
}
fn probe_flags(flags: u32) -> Result<(), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    let mut child =
        start_flags("cmd.exe /k", 80, 24, core::ptr::null_mut(), flags).map_err(|_| ())?;
    let mut trace = String::new();
    pump(&mut child, &mut terminal, &mut trace, 50)?;
    child.write(b"echo FLAG-MARKER\r").map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 50)?;
    child.resize(72, 20).map_err(|_| ())?;
    terminal.resize(72, 20).map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 50)?;
    child.write(b"cls\recho CLEAR-MARKER\r").map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 50)?;
    let dump = terminal.dump().map_err(|_| ())?;
    let screen = dump.split("scrollback rows=").next().ok_or(())?;
    let rows = super::replay_stress::text_rows(screen);
    if !rows.iter().any(|row| row.starts_with("CLEAR-MARKER"))
        || rows.iter().any(|row| row.starts_with("FLAG-MARKER"))
    {
        return Err(());
    }
    platform::write_file(&format!("C:\\v7\\tui-flags-{flags}.txt"), trace.as_bytes())
        .map_err(|_| ())?;
    Ok(())
}
fn powershell() -> Result<(), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    let mut child = start(
        "powershell.exe -NoLogo -NoProfile",
        80,
        24,
        core::ptr::null_mut(),
    )
    .map_err(|_| ())?;
    let mut trace = String::new();
    pump(&mut child, &mut terminal, &mut trace, 200)?;
    child.write(b"cd C:\\Users\\Sal\r").map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 100)?;
    for resized in [false, true] {
        let markers = trace.matches("SIZE:80:24:TOP:").count();
        if resized {
            for (cols, rows) in [
                (96, 30),
                (90, 24),
                (80, 20),
                (76, 18),
                (72, 30),
                (90, 20),
                (80, 24),
            ] {
                terminal.resize(cols, rows).map_err(|_| ())?;
                child.resize(cols, rows).map_err(|_| ())?;
                pump(&mut child, &mut terminal, &mut trace, 10)?;
            }
        }
        child.write(b"ls\r").map_err(|_| ())?;
        pump(&mut child, &mut terminal, &mut trace, 100)?;
        for _ in 0..2 {
            child.write(b"\x0c").map_err(|_| ())?;
            pump(&mut child, &mut terminal, &mut trace, 50)?;
        }
        child.write(b"[Console]::WriteLine(('SIZE:{0}:{1}:TOP:{2}' -f [Console]::WindowWidth,[Console]::WindowHeight,[Console]::CursorTop))\r").map_err(|_| ())?;
        pump(&mut child, &mut terminal, &mut trace, 100)?;
        platform::write_file("C:\\v7\\tui-trace.txt", trace.as_bytes()).map_err(|_| ())?;
        platform::write_file(
            "C:\\v7\\tui-grid.txt",
            terminal.dump().map_err(|_| ())?.as_bytes(),
        )
        .map_err(|_| ())?;
        if trace.contains("ArgumentOutOfRangeException")
            || trace.matches("SIZE:80:24:TOP:").count() <= markers
        {
            return Err(());
        }
    }
    platform::debug(&format!("ConPTY resilience: {} trace bytes\n", trace.len()));
    Ok(())
}
fn pump(
    child: &mut ConPty,
    terminal: &mut Terminal,
    trace: &mut String,
    ticks: u16,
) -> Result<(), ()> {
    for _ in 0..ticks {
        let mut bytes = [0; 8192];
        let count = child.drain(&mut bytes);
        let bytes = bytes.get(..count).ok_or(())?;
        trace.push_str(&String::from_utf8_lossy(bytes));
        terminal.write(bytes);
        let mut replies = [0; 8192];
        let count = terminal.replies(&mut replies).map_err(|_| ())?;
        child
            .write(replies.get(..count).ok_or(())?)
            .map_err(|_| ())?;
        platform::pause_ms(10);
    }
    Ok(())
}

fn protocols() -> Result<(), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    let command = "powershell.exe -NoLogo -NoProfile -Command \"[Console]::Write([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('DQpDQVNFOmFsdGVybmF0ZQ0KG1s/MTA0OWhBTFQbWz8xMDQ5bA0KQ0FTRTpwYXN0ZQ0KG1s/MjAwNGgNCkNBU0U6Zm9jdXMNChtbPzEwMDRoDQpDQVNFOnN5bmMNChtbPzIwMjZoU1lOQxtbPzIwMjZsDQpDQVNFOmtpdHR5DQobWz4xdQ0KQ0FTRTpsaW5rDQobXTg7O2h0dHBzOi8vZXhhbXBsZS5vcmcHTElOSxtdODs7Bw0KQ0FTRTpjbGlwYm9hcmQNChtdNTI7YztWamN0UTB4SlVBPT0HDQpDQVNFOmNvbG9yDQobWzM4OzI7MTM7NTc7OTFtQ09MT1IbW20NCkNBU0U6bW91c2UNChtbPzEwMDA7MTAwNmgNCkNBU0U6Y3Vyc29yDQobWzUgcQ0KQ0FTRTp0aXRsZQ0KG10yO1Y3LVRJVExFBw0KQ0FTRTpxdWVyeQ0KG1tjG1s2bg0KRE9ORQ0K')))\"";
    let mut child = start(command, 80, 24, core::ptr::null_mut()).map_err(|_| ())?;
    let mut trace = String::new();
    pump(&mut child, &mut terminal, &mut trace, 100)?;
    platform::write_file("C:\\v7\\tui-protocols.txt", trace.as_bytes()).map_err(|_| ())?;
    if !trace.contains("DONE") {
        return Err(());
    }
    Ok(())
}

fn live_numbered() -> Result<(), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
    let mut child = start("powershell.exe -NoLogo -NoProfile -Command \"1..240 | ForEach-Object { [Console]::WriteLine(('N{0:0000}' -f $_)); Start-Sleep -Milliseconds 5 }\"",80,24,core::ptr::null_mut()).map_err(|_| ())?;
    let mut trace = String::new();
    for step in 0..300 {
        if step < 240 && step % 4 == 0 {
            let cols = [80, 77, 73, 70, 100, 48, 120, 60]
                .get(step / 4 % 8)
                .copied()
                .ok_or(())?;
            let rows = [24, 20, 30, 12, 40].get(step / 4 % 5).copied().ok_or(())?;
            terminal.resize(cols, rows).map_err(|_| ())?;
            child.resize(cols, rows).map_err(|_| ())?;
            terminal.scroll(Some(-3));
        }
        pump(&mut child, &mut terminal, &mut trace, 1)?;
    }
    pump(&mut child, &mut terminal, &mut trace, 200)?;
    terminal.scroll(None);
    let dump = terminal.dump().map_err(|_| ())?;
    platform::write_file("C:\\v7\\tui-numbered.txt", dump.as_bytes()).map_err(|_| ())?;
    platform::write_file("C:\\v7\\tui-numbered-trace.txt", trace.as_bytes()).map_err(|_| ())?;
    let (screen, history) = dump.split_once("scrollback rows=").ok_or(())?;
    let numbers: alloc::vec::Vec<_> = super::replay_stress::text_rows(history)
        .into_iter()
        .chain(super::replay_stress::text_rows(screen))
        .filter(|line| line.starts_with('N'))
        .collect();
    let expected: alloc::vec::Vec<_> = (1..=240).map(|n| format!("N{n:04}")).collect();
    if numbers != expected {
        return Err(());
    }
    Ok(())
}

fn start(
    command: &str,
    cols: u16,
    rows: u16,
    window: *mut core::ffi::c_void,
) -> Result<ConPty, u32> {
    start_flags(command, cols, rows, window, 0)
}
fn start_flags(
    command: &str,
    cols: u16,
    rows: u16,
    window: *mut core::ffi::c_void,
    flags: u32,
) -> Result<ConPty, u32> {
    #[cfg(feature = "conpty-experiment")]
    if let Some(path) = platform::arguments()
        .windows(2)
        .find(|a| a.first().is_some_and(|v| v == "--conpty-library"))
        .and_then(|a| a.get(1))
    {
        return ConPty::start_with_library(command, cols, rows, window, flags, path);
    }
    let settings = crate::settings::Settings::load(&platform::arguments()).map_err(|()| 87_u32)?;
    let preference = match settings.conpty {
        "system" => v7_backend_conpty::Preference::System,
        "bundled" => v7_backend_conpty::Preference::Bundled,
        _ => v7_backend_conpty::Preference::Auto,
    };
    ConPty::start_selected(command, cols, rows, window, flags, preference)
}

fn native_input() -> Result<(), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    let mut child = start(
        "C:\\v7\\conpty-input-fixture.exe",
        80,
        24,
        core::ptr::null_mut(),
    )
    .map_err(|_| ())?;
    let mut trace = String::new();
    pump(&mut child, &mut terminal, &mut trace, 100)?;
    if !trace.contains("READY") || !terminal.mode(9001) {
        return Err(());
    }
    native_keys(&mut child)?;
    child.write(b"\x1b[<0;1;1M\x1b[<0;1;1m").map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 400)?;
    let receipt = platform::read_file("C:\\v7\\tui-native.txt").map_err(|_| ())?;
    platform::debug(core::str::from_utf8(&receipt).map_err(|_| ())?);
    child
        .exit_code()
        .filter(|&code| code == 0)
        .map(|_| ())
        .ok_or(())
}

fn native_keys(child: &mut ConPty) -> Result<(), ()> {
    use v7_core::input::{Action, Modifiers, Sides, Text, WindowsKey};
    for (vk, sc, text, action, modifiers, repeat_count) in [
        (
            65,
            30,
            Text::Committed("A"),
            Action::Press,
            Modifiers {
                shift: Sides::Left,
                ..Modifiers::default()
            },
            3,
        ),
        (65, 30, Text::None, Action::Release, Modifiers::default(), 1),
        (
            69,
            18,
            Text::Committed("€"),
            Action::Press,
            Modifiers {
                ctrl: Sides::Left,
                alt: Sides::Right,
                altgr: true,
                ..Modifiers::default()
            },
            1,
        ),
        (
            222,
            40,
            Text::Preedit,
            Action::Press,
            Modifiers::default(),
            1,
        ),
    ] {
        let key = WindowsKey {
            control_character: None,
            repeat_count,
            virtual_key: vk,
            scan_code: sc,
            extended: false,
            action,
            modifiers,
            text,
            unshifted: None,
        };
        let mut bytes = [0; 256];
        let count = v7_core::win32_input::encode(key, &mut bytes).ok_or(())?;
        child.write(bytes.get(..count).ok_or(())?).map_err(|_| ())?;
    }
    Ok(())
}
