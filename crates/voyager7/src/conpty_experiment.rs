//! Opt-in measurements only; no production resize policy is changed.
use super::{platform, pump, start_flags};
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use v7_vt::Terminal;

pub fn run() -> Result<(), ()> {
    let args = platform::arguments();
    let policy = args
        .windows(2)
        .find(|a| a.first().is_some_and(|v| v == "--policy"))
        .and_then(|a| a.get(1))
        .map_or("baseline", String::as_str);
    let flags = if args.iter().any(|a| a == "--quirk") {
        2
    } else {
        0
    };
    let mut report = String::new();
    let mut passed = true;
    for run in 0..10 {
        let (ok, count) = storm(policy, flags, run)?;
        passed &= ok;
        writeln!(
            report,
            "{policy} flags={flags} run={run} pass={ok} retained={count}/240"
        )
        .map_err(|_| ())?;
        platform::write_file("C:\\v7\\tui-results.txt", report.as_bytes()).map_err(|_| ())?;
    }
    if args.iter().any(|a| a == "--extra-probes") {
        super::protocols()?;
        for flags in [0, 2, 4, 6] {
            super::probe_flags(flags)?;
        }
        super::powershell()?;
        bug2()?;
        platform::write_file("C:\\v7\\tui-probes.txt", b"PASS").map_err(|_| ())?;
    }
    if passed { Ok(()) } else { Err(()) }
}
fn numbers(terminal: &Terminal) -> Result<Vec<String>, ()> {
    let dump = terminal.dump().map_err(|_| ())?;
    let (screen, history) = dump.split_once("scrollback rows=").ok_or(())?;
    Ok(crate::conpty_smoke::replay_stress::text_rows(history)
        .into_iter()
        .chain(crate::conpty_smoke::replay_stress::text_rows(screen))
        .filter(|row| row.starts_with('N'))
        .collect())
}
fn storm(policy: &str, flags: u32, run: u32) -> Result<(bool, usize), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
    let mut child = start_flags("powershell.exe -NoLogo -NoProfile -Command \"1..240 | ForEach-Object { [Console]::WriteLine(('N{0:0000}' -f $_)); Start-Sleep -Milliseconds 5 }\"",80,24,core::ptr::null_mut(),flags).map_err(|_| ())?;
    let mut trace = String::new();
    let mut events = String::new();
    for step in 0..300 {
        if step < 240 && step % 4 == 0 && policy != "defer" {
            let cols = *[80, 77, 73, 70, 100, 48, 120, 60]
                .get(step / 4 % 8)
                .ok_or(())?;
            let rows = *[24, 20, 30, 12, 40].get(step / 4 % 5).ok_or(())?;
            if policy == "drain" {
                pump(&mut child, &mut terminal, &mut trace, 1)?;
            }
            if run == 0 {
                write!(
                    events,
                    "BEFORE step={step} offset={} size={cols}x{rows}\n{}\n",
                    trace.len(),
                    snapshot(&terminal)?
                )
                .map_err(|_| ())?;
            }
            let wrap = terminal.mode(7);
            if policy == "no-reflow" {
                terminal.write(b"\x1b[?7l");
            }
            if policy == "reverse" {
                child.resize(cols, rows).map_err(|_| ())?;
                terminal.resize(cols, rows).map_err(|_| ())?;
            } else {
                terminal.resize(cols, rows).map_err(|_| ())?;
                child.resize(cols, rows).map_err(|_| ())?;
            }
            if run == 0 {
                write!(
                    events,
                    "RESIZED offset={}\n{}\n",
                    trace.len(),
                    snapshot(&terminal)?
                )
                .map_err(|_| ())?;
            }
            if policy == "no-reflow" && wrap {
                terminal.write(b"\x1b[?7h");
            }
            terminal.scroll(Some(-3));
        }
        pump(&mut child, &mut terminal, &mut trace, 1)?;
        if run == 0 {
            write!(
                events,
                "PUMP step={step} offset={}\n{}\n",
                trace.len(),
                snapshot(&terminal)?
            )
            .map_err(|_| ())?;
        }
    }
    pump(&mut child, &mut terminal, &mut trace, 200)?;
    if policy == "defer" {
        terminal.resize(70, 40).map_err(|_| ())?;
        child.resize(70, 40).map_err(|_| ())?;
        pump(&mut child, &mut terminal, &mut trace, 50)?;
    }
    terminal.scroll(None);
    save(run, &trace, &events, &terminal)?;
    let numbers = numbers(&terminal)?;
    let expected: Vec<_> = (1..=240).map(|n| format!("N{n:04}")).collect();
    Ok((numbers == expected, numbers.len()))
}
fn bug2() -> Result<(), ()> {
    let mut terminal = Terminal::new(107, 31).map_err(|_| ())?;
    terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
    let mut child = start_flags(
        "powershell.exe -NoLogo -NoProfile",
        107,
        31,
        core::ptr::null_mut(),
        0,
    )
    .map_err(|_| ())?;
    let mut trace = String::new();
    pump(&mut child, &mut terminal, &mut trace, 200)?;
    child
        .write(b"cd C:\\Users\\Sal\r1..100 | ForEach-Object { Write-Output $_ }\r")
        .map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 200)?;
    // 8 px cells, 10 px horizontal padding: 866 -> 830 -> 816.
    for cols in [107, 102, 100] {
        terminal.resize(cols, 31).map_err(|_| ())?;
        child.resize(cols, 31).map_err(|_| ())?;
        pump(&mut child, &mut terminal, &mut trace, 30)?;
    }
    child.write(b"ls\r").map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 100)?;
    for _ in 0..2 {
        child.write(b"\x0c").map_err(|_| ())?;
        pump(&mut child, &mut terminal, &mut trace, 50)?;
    }
    child.write(b"[Console]::WriteLine(('BUG2:{0}:{1}:TOP:{2}' -f [Console]::WindowWidth,[Console]::WindowHeight,[Console]::CursorTop))\r").map_err(|_| ())?;
    pump(&mut child, &mut terminal, &mut trace, 100)?;
    platform::write_file("C:\\v7\\tui-bug2.txt", trace.as_bytes()).map_err(|_| ())?;
    if trace.contains("ArgumentOutOfRangeException") || !trace.contains("BUG2:100:31:TOP:") {
        return Err(());
    }
    Ok(())
}

fn snapshot(terminal: &Terminal) -> Result<String, ()> {
    let dump = terminal.dump().map_err(|_| ())?;
    let (screen, history) = dump.split_once("scrollback rows=").ok_or(())?;
    Ok(format!(
        "screen={:?} history={:?}",
        crate::conpty_smoke::replay_stress::text_rows(screen),
        crate::conpty_smoke::replay_stress::text_rows(history)
    ))
}

fn save(run: u32, trace: &str, events: &str, terminal: &Terminal) -> Result<(), ()> {
    platform::write_file(
        &format!("C:\\v7\\tui-storm-{run}-trace.txt"),
        trace.as_bytes(),
    )
    .map_err(|_| ())?;
    platform::write_file(
        &format!("C:\\v7\\tui-storm-{run}-grid.txt"),
        terminal.dump().map_err(|_| ())?.as_bytes(),
    )
    .map_err(|_| ())?;
    if run == 0 {
        platform::write_file("C:\\v7\\tui-events.txt", events.as_bytes()).map_err(|_| ())?;
    }
    Ok(())
}
