//! Deterministic replay invariants shared by host tests and both VM smoke runs.
use alloc::{format, string::String, vec::Vec};
use v7_vt::Terminal;
pub(crate) fn text_rows(dump: &str) -> Vec<String> {
    dump.lines()
        .filter(|line| line.starts_with("row "))
        .map(|line| {
            line.split('[')
                .skip(1)
                .filter_map(|cell| cell.split(']').next())
                .collect::<String>()
                .replace("\\u{0000}", "")
                .trim()
                .into()
        })
        .collect()
}
pub fn run() -> Result<(), ()> {
    let mut terminal = Terminal::new(80, 24).map_err(|_| ())?;
    terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
    for number in 0..240 {
        let cols = [80, 77, 73, 70, 100, 48, 120, 60]
            .get(number % 8)
            .copied()
            .ok_or(())?;
        let rows = [24, 20, 30, 12, 40].get(number % 5).copied().ok_or(())?;
        terminal.resize(cols, rows).map_err(|_| ())?;
        terminal.write(format!("N{number:04}\r\n").as_bytes());
        if number % 3 == 0 {
            terminal.scroll(Some(-3));
        }
    }
    terminal.scroll(None);
    let dump = terminal.dump().map_err(|_| ())?;
    let (screen, history) = dump.split_once("scrollback rows=").ok_or(())?;
    let numbers: Vec<_> = text_rows(history)
        .into_iter()
        .chain(text_rows(screen))
        .filter(|line| line.starts_with('N'))
        .collect();
    let expected: Vec<_> = (0..240).map(|n| format!("N{n:04}")).collect();
    if numbers != expected {
        return Err(());
    }
    terminal.write(b"\x1b[?1049h");
    for (cols, rows) in [(80, 24), (40, 12), (120, 40), (60, 20), (80, 24)] {
        terminal.resize(cols, rows).map_err(|_| ())?;
        terminal.write(b"\x1b[2J\x1b[HTUI-marker");
        let dump = terminal.dump().map_err(|_| ())?;
        if !text_rows(&dump)
            .first()
            .is_some_and(|row| row.starts_with("TUI-marker"))
        {
            return Err(());
        }
    }
    terminal.write(b"\x1b[?1049l");
    Ok(())
}
