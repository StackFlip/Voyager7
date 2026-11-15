//! Guest seam probe: the real console is the oracle, read through the agent.
use crate::platform;
use alloc::{format, string::String};
use core::fmt::Write;
use v7_backend_conpty::{ConPty, Preference};
use v7_vt::{Terminal, render::RenderState};

pub fn run(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b8",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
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
    // Windows 10 shells write VT, which the hook forwards without touching the
    // native cells, so there the native grid is not an oracle for the text. The
    // geometry above still is; ordered history is checked from the dumps.
    if platform::fonts::environment("V7_ORACLE_VT_OWNED") == "1" {
        return Ok(());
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
    terminal.set_resize_reflow(false);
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

/// Guest helper checks both cursor APIs across two injected writers. Its exit code
/// is the assertion result; the scraper is drained throughout to serve barriers.
pub fn query(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "C:\\v7\\b8\\b8_query.exe",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
    for _ in 0..100 {
        settle(&mut backend, &mut terminal, 100);
        if let Some(code) = backend.exit_code() {
            platform::write_file(
                path,
                format!(
                    "query exit={code}\r\n{}",
                    terminal.dump().map_err(|_| 1_u32)?
                )
                .as_bytes(),
            )?;
            return if code == 0 { Ok(()) } else { Err(code) };
        }
    }
    Err(1460)
}

/// Keep the parent shell alive across an interactive nested shell and native echo.
pub fn mixed(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b8",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
    let mut report = String::new();
    settle(&mut backend, &mut terminal, 500);
    for (stage,command) in [
        "echo B8_CMD_MARKER\r",
        "powershell -NoLogo -NoProfile\r",
        "$PSVersionTable.PSVersion.ToString() | Out-File -Encoding ASCII C:\\v7\\b8\\powershell-version.txt; Write-Output B8_VERSION_WRITTEN\r",
        "echo B8_PS_MARKER\r",
        "exit\r",
        "typing-after-ps",
        "\x1b[27;1;27;1;0;1_",
        "cls\r",
        "echo B8_AFTER_CLS\r",
    ].into_iter().enumerate() {
        backend.write(command.as_bytes())?;
        let passed = mixed_wait(&mut backend, &mut terminal, stage)?;
        writeln!(report,"{command:?} pass={passed} exit={:?} cursor={:?}",backend.exit_code(),terminal.cursor_position()).map_err(|_|1_u32)?;
        platform::write_file(path,report.as_bytes())?;
        platform::write_file(&format!("{path}.terminal"),terminal.dump().map_err(|_|1_u32)?.as_bytes())?;
        platform::write_file(&format!("{path}.stage-{stage}.txt"),screen_text(&mut terminal)?.as_bytes())?;
        if !passed || backend.exit_code().is_some() { return Err(13); }
    }
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 1000);
    if backend.exit_code() != Some(0) {
        return Err(13);
    }
    Ok(())
}
fn mixed_wait(backend: &mut ConPty, terminal: &mut Terminal, stage: usize) -> Result<bool, u32> {
    for _ in 0..80 {
        settle(backend, terminal, 100);
        let text = screen_text(terminal)?;
        let last = text
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        let line = |marker: &str| text.lines().any(|line| line.trim() == marker);
        let passed = match stage {
            0 => line("B8_CMD_MARKER"),
            1 => last.trim_end() == "PS C:\\v7\\b8>",
            2 => line("B8_VERSION_WRITTEN") && last.trim_end() == "PS C:\\v7\\b8>",
            3 => line("B8_PS_MARKER") && last.trim_end() == "PS C:\\v7\\b8>",
            4 | 6 => last.trim_end() == "C:\\v7\\b8>",
            5 => last.trim_end() == "C:\\v7\\b8>typing-after-ps",
            7 => {
                last.trim_end() == "C:\\v7\\b8>"
                    && !text.contains("B8_")
                    && !text.contains("typing-after-ps")
            }
            8 => line("B8_AFTER_CLS") && last.trim_end() == "C:\\v7\\b8>",
            _ => false,
        };
        if passed {
            return Ok(true);
        }
        if backend.exit_code().is_some() {
            break;
        }
    }
    Ok(false)
}
fn screen_text(terminal: &mut Terminal) -> Result<String, u32> {
    let mut state = RenderState::new().map_err(|_| 8_u32)?;
    state.update(terminal).map_err(|_| 8_u32)?;
    state.visit_all().map_err(|_| 87_u32)?;
    let mut result = String::with_capacity(80 * 24);
    while state.next_dirty_row().map_err(|_| 87_u32)?.is_some() {
        for column in 0..state.columns {
            let mut text = [0; 32];
            let (length, wide, _) = state.cell(column, &mut text).map_err(|_| 87_u32)?;
            if wide == 2 {
                continue;
            }
            if length == 0 {
                result.push(' ');
            } else {
                result.push_str(
                    core::str::from_utf8(text.get(..length).ok_or(87_u32)?).map_err(|_| 87_u32)?,
                );
            }
        }
        result.push('\n');
    }
    Ok(result)
}

/// Assert cwd notices across nested readers, including restoration on exit.
pub fn cwd(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b8",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
    terminal.cmd_directory.enabled = true;
    let mut report = String::new();
    for (stage, (command, expected, delay)) in [
        ("", "C:\\v7\\b8", 500),
        ("cd /d C:\\Windows\r", "C:\\Windows", 200),
        ("cmd /d\r", "C:\\Windows", 500),
        ("cd /d C:\\v7\\b8\r", "C:\\v7\\b8", 200),
        ("powershell -NoLogo -NoProfile\r", "C:\\v7\\b8", 4000),
        ("cd C:\\Windows\r", "C:\\Windows", 200),
        ("exit\r", "C:\\v7\\b8", 500),
        ("exit\r", "C:\\Windows", 500),
        ("cd /d C:\\v7\\b8\r", "C:\\v7\\b8", 200),
    ]
    .into_iter()
    .enumerate()
    {
        if !command.is_empty() {
            backend.write(command.as_bytes())?;
        }
        settle(&mut backend, &mut terminal, delay);
        let mut passed = false;
        for _ in 0..40 {
            passed = terminal
                .cmd_directory
                .directory
                .as_deref()
                .is_some_and(|directory| directory.eq_ignore_ascii_case(expected));
            if passed || backend.exit_code().is_some() {
                break;
            }
            settle(&mut backend, &mut terminal, 100);
        }
        writeln!(
            report,
            "stage={stage} command={command:?} expected={expected:?} actual={:?} pass={passed}",
            terminal.cmd_directory.directory
        )
        .map_err(|_| 1_u32)?;
        platform::write_file(path, report.as_bytes())?;
        if !passed || backend.exit_code().is_some() {
            platform::write_file(
                &format!("{path}.terminal"),
                terminal.dump().map_err(|_| 1_u32)?.as_bytes(),
            )?;
            return Err(13);
        }
    }
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 1000);
    if backend.exit_code() == Some(0) {
        Ok(())
    } else {
        Err(13)
    }
}

/// Exercise chronological history while producer credit and resize barriers are active.
pub fn history(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b8",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
    terminal
        .configure(&v7_vt::Options::parse("scrollback-max-bytes 10000000").map_err(|_| 1_u32)?)
        .map_err(|_| 1_u32)?;
    terminal
        .set_resize_pull_scrollback(false)
        .map_err(|_| 1_u32)?;
    settle(&mut backend, &mut terminal, 500);
    backend.write(b"dir /s C:\\v7\\b8\\tree\r")?;
    settle(&mut backend, &mut terminal, 5000);
    platform::write_file(
        &format!("{path}.dir"),
        terminal.dump().map_err(|_| 1_u32)?.as_bytes(),
    )?;
    check(&mut backend, &mut terminal, path)?;
    let mut report = String::from("PASS dir /s visible oracle\r\n");
    backend.write(b"cls\r")?;
    settle(&mut backend, &mut terminal, 200);
    backend.write(b"for /l %i in (1,1,3000) do @echo B8STORM_%i\r")?;
    for index in 0..30 {
        settle(&mut backend, &mut terminal, 10);
        backend.resize_barrier(|bytes| terminal.write(bytes))?;
        let (columns, rows) = if index % 2 == 0 { (100, 30) } else { (80, 24) };
        terminal.resize(columns, rows).map_err(|_| 1_u32)?;
        backend.resize(columns, rows)?;
        settle(&mut backend, &mut terminal, 20);
        check(
            &mut backend,
            &mut terminal,
            &format!("{path}.resize-{index}"),
        )?;
        writeln!(report, "PASS resize {index}: {columns}x{rows}").map_err(|_| 1_u32)?;
        platform::write_file(&format!("{path}.report"), report.as_bytes())?;
        // The snapshot barrier leaves producers paused. A same-geometry command
        // resumes them without invoking Terminal::resize again.
        backend.resize(columns, rows)?;
    }
    settle(&mut backend, &mut terminal, 5000);
    check(&mut backend, &mut terminal, path)?;
    platform::write_file(
        &format!("{path}.storm"),
        terminal.dump().map_err(|_| 1_u32)?.as_bytes(),
    )?;
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 1000);
    if backend.exit_code() != Some(0) {
        return Err(13);
    }
    report.push_str("PASS 30-resize storm visible oracle\r\nexit=0\r\n");
    platform::write_file(&format!("{path}.report"), report.as_bytes())
}

/// Play `+boo` through the hooked console at a size that fits its 100x41 artwork.
/// Writes the screen before, four times while playing, and after Esc; the host
/// checks each playing dump against the artwork's frames.
pub fn boo(path: &str) -> Result<(), u32> {
    let (columns, rows) = (120, 49);
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b8",
        columns,
        rows,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(columns, rows).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
    let dump = |terminal: &mut Terminal, name: &str| -> Result<(), u32> {
        platform::write_file(
            &format!("{path}.{name}"),
            terminal.dump().map_err(|_| 1_u32)?.as_bytes(),
        )
    };
    settle(&mut backend, &mut terminal, 500);
    backend.write(b"echo PRIMARY-SCREEN-MARKER\r")?;
    settle(&mut backend, &mut terminal, 500);
    dump(&mut terminal, "before")?;
    let program = platform::arguments().into_iter().next().ok_or(87_u32)?;
    // The program is a GUI-subsystem image: without /wait cmd returns to its prompt
    // at once and would read the Escape meant for the animation.
    backend.write(format!("start /b /wait {program} +boo\r").as_bytes())?;
    settle(&mut backend, &mut terminal, 2500);
    for frame in 0..4 {
        dump(&mut terminal, &format!("playing-{frame}"))?;
        settle(&mut backend, &mut terminal, 330);
    }
    if backend.exit_code().is_some() {
        return Err(13);
    }
    backend.write(b"\x1b[27;1;27;1;0;1_")?;
    settle(&mut backend, &mut terminal, 1500);
    dump(&mut terminal, "after")?;
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 1000);
    platform::write_file(
        path,
        format!(
            "columns={columns} rows={rows} exit={:?}\r\n",
            backend.exit_code()
        )
        .as_bytes(),
    )?;
    if backend.exit_code() == Some(0) {
        Ok(())
    } else {
        Err(13)
    }
}

/// Windows larger than the desktop measured in the console's default font, then
/// back: each size must be taken, written to and match the native cells.
pub fn large(path: &str) -> Result<(), u32> {
    let mut backend = ConPty::start_selected(
        "cmd.exe /d /k cd /d C:\\v7\\b8",
        80,
        24,
        core::ptr::null_mut(),
        0,
        Preference::Scraper,
    )?;
    let mut terminal = Terminal::new(80, 24).map_err(|_| 1_u32)?;
    terminal.set_resize_reflow(false);
    terminal
        .set_resize_pull_scrollback(false)
        .map_err(|_| 1_u32)?;
    let mut report = String::new();
    settle(&mut backend, &mut terminal, 500);
    for (index, (columns, rows)) in [(250, 100), (300, 120), (512, 200), (120, 49), (80, 24)]
        .into_iter()
        .enumerate()
    {
        backend.resize_barrier(|bytes| terminal.write(bytes))?;
        terminal.resize(columns, rows).map_err(|_| 1_u32)?;
        backend.resize(columns, rows)?;
        settle(&mut backend, &mut terminal, 500);
        backend.write(format!("echo B8LARGE_{index}_{columns}x{rows}\r").as_bytes())?;
        settle(&mut backend, &mut terminal, 700);
        if backend.exit_code().is_some() {
            writeln!(report, "FAIL {columns}x{rows}: backend exited").map_err(|_| 1_u32)?;
            platform::write_file(path, report.as_bytes())?;
            return Err(13);
        }
        let text = screen_text(&mut terminal)?;
        if !text.contains(&format!("\nB8LARGE_{index}_{columns}x{rows}")) {
            writeln!(report, "FAIL {columns}x{rows}: output missing").map_err(|_| 1_u32)?;
            platform::write_file(path, report.as_bytes())?;
            return Err(13);
        }
        check(&mut backend, &mut terminal, &format!("{path}.size-{index}"))?;
        writeln!(report, "PASS {columns}x{rows}").map_err(|_| 1_u32)?;
        platform::write_file(path, report.as_bytes())?;
    }
    backend.write(b"exit\r")?;
    settle(&mut backend, &mut terminal, 1000);
    if backend.exit_code() == Some(0) {
        Ok(())
    } else {
        Err(13)
    }
}
