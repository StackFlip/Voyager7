//! Guest seam probe: the real console is the oracle, read through the agent.
use crate::platform;
use alloc::{format, string::String};
use core::fmt::Write;
use v7_backend_conpty::{ConPty, Preference};
use v7_vt::{Terminal, render::RenderState};

pub fn run(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal
        .configure(&v7_vt::Options::parse("scrollback-max-bytes 10000000").map_err(|_| 1_u32)?)
        .map_err(|_| 1_u32)?;
    terminal
        .set_resize_pull_scrollback(false)
        .map_err(|_| 1_u32)?;
    let mut report = String::new();
    settle(&mut backend, &mut terminal, 500);
    for command in [
        "echo B7_ECHO\r",
        "dir C:\\v7\\b7\r",
        "cls\r",
        "dir /s C:\\v7\\b7\r",
        "typed-characters",
        "\x1b[27;1;27;1;0;1_",
        "\x03",
    ] {
        backend.write(command.as_bytes())?;
        settle(&mut backend, &mut terminal, 500);
        check(&mut backend, &mut terminal, path)?;
        write!(report, "PASS {command:?}\r\n").map_err(|_| 1_u32)?;
        backend.resize(80, 24)?;
        settle(&mut backend, &mut terminal, 100);
    }
    backend.resize_barrier(|b| terminal.write(b))?;
    terminal.resize(100, 30).map_err(|_| 1_u32)?;
    backend.resize(100, 30)?;
    settle(&mut backend, &mut terminal, 500);
    check(&mut backend, &mut terminal, path)?;
    report.push_str("PASS resize 100x30\r\n");
    backend.resize(100, 30)?;
    settle(&mut backend, &mut terminal, 100);
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 500);
    write!(report, "exit={:?}\r\n", backend.exit_code()).map_err(|_| 1_u32)?;
    platform::write_file(&format!("{path}.report"), report.as_bytes())?;
    platform::write_file(
        &format!("{path}.terminal"),
        terminal.dump().map_err(|_| 1_u32)?.as_bytes(),
    )
}
fn settle(backend: &mut ConPty, terminal: &mut Terminal, milliseconds: u32) {
    for _ in 0..milliseconds.div_ceil(10) {
        let mut bytes = [0; 8192];
        for _ in 0..128 {
            let count = backend.drain(&mut bytes);
            terminal.write(bytes.get(..count).unwrap_or_default());
            if count < bytes.len() {
                break;
            }
        }
        platform::pause_ms(10);
    }
}
fn check(backend: &mut ConPty, terminal: &mut Terminal, path: &str) -> Result<(), u32> {
    backend.snapshot_barrier(path, |bytes| terminal.write(bytes))?;
    let bytes = platform::read_file(path)?;
    let word = |offset| -> Result<u16, u32> {
        Ok(u16::from_le_bytes(
            bytes
                .get(offset..offset + 2)
                .ok_or(87_u32)?
                .try_into()
                .map_err(|_| 87_u32)?,
        ))
    };
    let columns = word(0)?;
    let top = word(4)?;
    let rows = word(6)?;
    let mut state = RenderState::new().map_err(|_| 1_u32)?;
    state.update(terminal).map_err(|_| 1_u32)?;
    if state.columns != columns || state.row_count != rows {
        return Err(13);
    }
    while let Some(row) = state.next_dirty_row().map_err(|_| 1_u32)? {
        for col in 0..columns {
            let offset =
                12 + (usize::from(top + row) * usize::from(columns) + usize::from(col)) * 4;
            let unit = word(offset)?;
            let mut text = [0; 32];
            let (count, _, _) = state.cell(col, &mut text).map_err(|_| 1_u32)?;
            let expected = char::from_u32(u32::from(unit)).unwrap_or(' ');
            let mut encoded = [0; 4];
            if text.get(..count) != Some(expected.encode_utf8(&mut encoded).as_bytes()) {
                platform::write_file(
                    &format!("{path}.mismatch"),
                    format!(
                        "row={row} col={col} expected={unit} actual={:?}",
                        text.get(..count)
                    )
                    .as_bytes(),
                )?;
                return Err(13);
            }
        }
    }
    Ok(())
}

pub fn metrics(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal
        .configure(&v7_vt::Options::parse("scrollback-max-bytes 10000000").map_err(|_| 1_u32)?)
        .map_err(|_| 1_u32)?;
    settle(&mut backend, &mut terminal, 500);
    let mut report = String::from("metric,trial,microseconds\r\n");
    for trial in 0..21 {
        settle(&mut backend, &mut terminal, 50);
        let start = platform::fonts::ticks();
        backend.write(b"x")?;
        let mut observed = false;
        let mut bytes = [0; 8192];
        for _ in 0..3_000_000 {
            let count = backend.drain(&mut bytes);
            if count != 0 {
                terminal.write(bytes.get(..count).ok_or(87_u32)?);
                observed = true;
                break;
            }
            if platform::fonts::elapsed_us(start) >= 3_000_000 {
                break;
            }
            platform::pause_ms(0);
        }
        if !observed {
            return Err(1460);
        }
        writeln!(
            report,
            "input-to-vt,{trial},{}",
            platform::fonts::elapsed_us(start)
        )
        .map_err(|_| 1_u32)?;
    }
    backend.write(b"\x1b[27;1;27;1;0;1_")?;
    settle(&mut backend, &mut terminal, 100);
    backend.write(b"for /l %i in (1,1,3000) do @echo B7LINE_%i\r")?;
    settle(&mut backend, &mut terminal, 3000);
    platform::write_file(
        &format!("{path}.burst"),
        terminal.dump().map_err(|_| 1_u32)?.as_bytes(),
    )?;
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 100);
    platform::write_file(path, report.as_bytes())
}
