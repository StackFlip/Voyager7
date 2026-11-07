#[path = "replay_stress.rs"]
mod replay_stress;
#[path = "conpty_resilience.rs"]
mod resilience;
#[path = "selection_stress.rs"]
mod selection_stress;
use crate::{backend, platform};
use v7_backend_conpty::ConPty;
use v7_core::input::{Action, Modifiers, Text, WindowsKey};
pub fn run() -> Result<(), ()> {
    if platform::arguments().iter().any(|a| a == "--boo-pacing") {
        return boo_pacing();
    }
    if platform::arguments().iter().any(|a| a == "--color-probe") {
        return color_probe();
    }
    if platform::arguments().iter().any(|a| a == "--tui-stress") {
        return stress();
    }
    if !ConPty::available() {
        platform::debug("ConPTY unavailable\n");
        return Ok(());
    }
    let mut terminal = v7_vt::Terminal::new(80, 24).map_err(|_| ())?;
    let mut child = ConPty::start(
        "cmd.exe /c echo voyager7-conpty-ok & exit 3",
        80,
        24,
        core::ptr::null_mut(),
    )
    .map_err(|_| ())?;
    wait(&mut child, &mut terminal, "voyager7-conpty-ok", true)?;
    if child.exit_code() != Some(3) {
        return Err(());
    }
    drop(child);
    platform::debug("ConPTY: marker and exit 3 passed\n");
    let mut child = ConPty::start("cmd.exe /k", 80, 24, core::ptr::null_mut()).map_err(|_| ())?;
    let mut encoder = v7_vt::key::Encoder::new().map_err(|_| ())?;
    for character in "echo typed-ok\r".chars() {
        let mut text = [0; 4];
        backend::key(
            &mut child,
            &mut encoder,
            &terminal,
            WindowsKey {
                control_character: None,
                repeat_count: 1,
                virtual_key: if character == '\r' { 13 } else { 0 },
                scan_code: 0,
                extended: false,
                action: Action::Press,
                modifiers: Modifiers::default(),
                text: Text::Committed(character.encode_utf8(&mut text)),
                unshifted: None,
            },
            &v7_core::interaction::Interaction::default(),
        )?;
    }
    wait(&mut child, &mut terminal, "typed-ok", false)?;
    platform::debug("ConPTY smoke: output, exit=3, encoded input passed\n");
    drop(child);
    burst()?;

    if ConPty::start("voyager7-missing-shell.exe", 80, 24, core::ptr::null_mut()).is_ok() {
        return Err(());
    }
    platform::debug("ConPTY: failed child startup cleanup passed\n");
    Ok(())
}
fn wait(
    child: &mut ConPty,
    terminal: &mut v7_vt::Terminal,
    marker: &str,
    exited: bool,
) -> Result<(), ()> {
    let mut state = v7_vt::render::RenderState::new().map_err(|_| ())?;
    state.update(terminal).map_err(|_| ())?;
    let mut screen = crate::screen::Screen::capture(&mut state)?;
    for _ in 0..1000 {
        backend::drain(child, terminal);
        state.update(terminal).map_err(|_| ())?;
        screen.update(&mut state)?;
        state.clean().map_err(|_| ())?;
        let found = screen.cells.chunks(80).any(|row| {
            row.iter()
                .take(marker.len())
                .zip(marker.chars())
                .all(|(cell, c)| cell.text.starts_with(c))
        });
        if (!exited || child.exit_code().is_some()) && found {
            return Ok(());
        }
        platform::pause_ms(10);
    }
    Err(())
}

fn burst() -> Result<(), ()> {
    let mut terminal = v7_vt::Terminal::new(80, 24).map_err(|_| ())?;
    let mut child = ConPty::start(
        r"cmd.exe /c dir /s C:\Windows\System32",
        80,
        24,
        core::ptr::null_mut(),
    )
    .map_err(|_| ())?;
    child.resize(100, 30).map_err(|_| ())?;
    terminal.resize(100, 30).map_err(|_| ())?;
    for _ in 0..50 {
        backend::drain(&mut child, &mut terminal);
        platform::pause_ms(10);
    }
    let allocations = platform::allocation_count();
    let mut ticks = 0;
    for _ in 0..300 {
        ticks += u32::from(backend::drain(&mut child, &mut terminal));
        platform::pause_ms(10);
    }
    let allocations = platform::allocation_count() - allocations;
    platform::debug(&alloc::format!(
        "ConPTY burst: active-ticks={ticks} allocations={allocations} cap=32768 bytes/tick (Backend + VT, no Renderer)\n"
    ));
    Ok(())
}

fn stress() -> Result<(), ()> {
    replay_stress::run()?;
    selection_stress::run()?;
    platform::debug("TUI replay and selection invariants passed\n");
    if ConPty::available() {
        resilience::run()?;
    }
    Ok(())
}

// Headless raw-byte regression probe: never attaches to an interactive desktop.
fn color_probe() -> Result<(), ()> {
    use v7_backend_conpty::Preference;
    if !ConPty::available() {
        return platform::write_file(
            "C:\\v7\\color-unavailable.txt",
            b"ConPTY unavailable; Scraper/Hook not implemented",
        )
        .map_err(|_| ());
    }
    for (name, preference) in [
        ("bundled", Preference::Bundled),
        ("system", Preference::System),
    ] {
        let mut terminal = v7_vt::Terminal::new(100, 45).map_err(|_| ())?;
        let mut child = ConPty::start_selected(
            "powershell.exe -NoLogo -NoProfile",
            100,
            45,
            core::ptr::null_mut(),
            0,
            preference,
        )
        .map_err(|_| ())?;
        child.set_legacy_default_colors(
            crate::settings::Settings::load(&platform::arguments())?.legacy_default_colors,
        );
        let mut trace = alloc::vec::Vec::new();
        for input in [
            b"".as_slice(),
            b"abc",
            b"\x7f\x7f\x7f",
            b"Get-Chi\t",
            b"\x03",
        ] {
            child.write(input).map_err(|_| ())?;
            for _ in 0..100 {
                let mut bytes = alloc::vec![0; 32768];
                let count = child.drain(&mut bytes);
                let bytes = bytes.get(..count).ok_or(())?;
                trace.extend_from_slice(bytes);
                terminal.write(bytes);
                let mut reply = [0; 8192];
                let count = terminal.replies(&mut reply).map_err(|_| ())?;
                if count > 0 {
                    child.write(reply.get(..count).ok_or(())?).map_err(|_| ())?;
                }
                platform::pause_ms(10);
            }
        }
        platform::write_file(&alloc::format!("C:\\v7\\color-{name}.bin"), &trace)
            .map_err(|_| ())?;
    }
    Ok(())
}

fn boo_pacing() -> Result<(), ()> {
    use alloc::{format, string::String, vec::Vec};
    use core::fmt::Write;
    use v7_backend_conpty::Preference;
    for (provider, preference) in [
        ("bundled", Preference::Bundled),
        ("system", Preference::System),
    ] {
        for version in ["before", "after"] {
            let mut child = ConPty::start_selected(
                &format!("cmd.exe /c C:\\v7\\boo-{version}.exe +boo"),
                100,
                45,
                core::ptr::null_mut(),
                0,
                preference,
            )
            .map_err(|_| ())?;
            let mut terminal = v7_vt::Terminal::new(100, 45).map_err(|_| ())?;
            let mut bytes = alloc::vec![0;32768];
            let mut trace = Vec::new();
            let mut times = String::new();
            let start = platform::fonts::ticks();
            while platform::fonts::elapsed_us(start) < 8_000_000 {
                let count = child.drain(&mut bytes);
                if count > 0 {
                    writeln!(
                        times,
                        "{} {} {}",
                        platform::fonts::elapsed_us(start),
                        trace.len(),
                        count
                    )
                    .map_err(|_| ())?;
                    let data = bytes.get(..count).ok_or(())?;
                    trace.extend_from_slice(data);
                    terminal.write(data);
                    let mut reply = [0; 8192];
                    let count = terminal.replies(&mut reply).map_err(|_| ())?;
                    if count > 0 {
                        child.write(reply.get(..count).ok_or(())?).map_err(|_| ())?;
                    }
                }
                platform::pause_ms(1);
            }
            platform::write_file(&format!("C:\\v7\\boo-{version}-{provider}.bin"), &trace)
                .map_err(|_| ())?;
            platform::write_file(
                &format!("C:\\v7\\boo-{version}-{provider}.times"),
                times.as_bytes(),
            )
            .map_err(|_| ())?;
        }
    }
    Ok(())
}
