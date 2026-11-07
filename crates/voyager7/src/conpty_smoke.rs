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
