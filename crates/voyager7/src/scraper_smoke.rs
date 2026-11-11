//! Guest seam probe: the real console is the oracle, read through the agent.
use crate::platform;
use alloc::{format, string::String};
use core::fmt::Write;
use v7_backend_conpty::{ConPty, Preference};
use v7_vt::{Terminal, render::RenderState};

pub fn run(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b7d",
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
        "for /l %i in (1,1,2200) do @echo B7_SATURATE_%i\r",
        "echo B7_ECHO\r",
        "powershell\r",
        "ls\r",
        "exit\r",
        "type-after-exit",
        "\x1b[27;1;27;1;0;1_",
        "powershell\r",
        "cls\r",
        "type-after-cls",
        "\x1b[27;1;27;1;0;1_",
        "Clear-Host\r",
        "type-after-clear-host",
        "\x1b[27;1;27;1;0;1_",
        "[Console]::BufferHeight = 3000\r",
        "[Console]::SetWindowPosition(0, 5)\r",
        "[Console]::SetWindowPosition(0, 25)\r",
        "exit\r",
        "cls\r",
        "type-after-cmd-cls",
        "typed-characters",
        "\x1b[27;1;27;1;0;1_",
        "\x03",
    ] {
        backend.write(command.as_bytes())?;
        settle(&mut backend, &mut terminal, 4000);
        platform::write_file(&format!("{path}.report"), report.as_bytes())?;
        check(&mut backend, &mut terminal, path)?;
        write!(report, "PASS {command:?}\r\n").map_err(|_| 1_u32)?;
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
            if count != 0 {
                trace_terminal(terminal);
            }
            if count < bytes.len() {
                break;
            }
        }
        platform::pause_ms(10);
    }
}
fn trace_terminal(terminal: &mut Terminal) {
    let path = platform::fonts::environment("V7_TERMINAL_TRACE");
    if path.is_empty() {
        return;
    }
    let mut log = platform::read_file(&path).unwrap_or_default();
    if log.len() >= 16 * 1024 * 1024 {
        return;
    }
    if let Ok(dump) = terminal.dump() {
        log.extend_from_slice(format!("ticks={}\n{dump}\n", platform::fonts::ticks()).as_bytes());
        let _ = platform::write_file(&path, &log);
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
    let cursor_row = word(10)?;
    let cursor_inside = cursor_row >= top && cursor_row < top + rows;
    if !cursor_inside && state.cursor.visible {
        return Err(13);
    }
    if cursor_inside && (state.cursor.column != word(8)? || state.cursor.row != cursor_row - top) {
        platform::write_file(
            &format!("{path}.cursor"),
            format!(
                "terminal={},{} conhost={},{} top={top}",
                state.cursor.column,
                state.cursor.row,
                word(8)?,
                word(10)?
            )
            .as_bytes(),
        )?;
        return Err(13);
    }
    while let Some(row) = state.next_dirty_row().map_err(|_| 1_u32)? {
        for col in 0..columns {
            let offset =
                12 + (usize::from(top + row) * usize::from(columns) + usize::from(col)) * 4;
            let unit = word(offset)?;
            let mut text = [0; 32];
            let (count, _, style) = state.cell(col, &mut text).map_err(|_| 1_u32)?;
            let attributes = word(offset + 2)?;
            let fg = console_color(&terminal.colors, attributes & 15, true)?;
            let bg = console_color(&terminal.colors, (attributes >> 4) & 15, false)?;
            if style.foreground != fg || style.background != bg {
                return Err(13);
            }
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

fn console_color(
    colors: &v7_core::colors::Colors,
    index: u16,
    foreground: bool,
) -> Result<[u8; 3], u32> {
    if foreground && index == 7 {
        return Ok(colors.foreground);
    }
    if !foreground && index == 0 {
        return Ok(colors.background);
    }
    let ansi = (index & 0b1010) | ((index & 1) << 2) | ((index & 4) >> 2);
    colors.palette.get(usize::from(ansi)).copied().ok_or(87)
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
