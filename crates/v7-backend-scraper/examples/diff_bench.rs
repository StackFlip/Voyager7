//! Re-run: `cargo run --release -p v7-backend-scraper --example diff_bench`.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
use std::{fmt::Write, hint::black_box, time::Instant};
use v7_backend_scraper::{Cell, Diff, Hints, Snapshot, ansi};
const N: usize = 2001;
fn baseline(old: &Snapshot, new: &Snapshot, output: &mut String) {
    output.clear();
    output.push_str("\x1b[0m\x1b[?7l");
    for y in 0..new.rows {
        if old.row(y) == new.row(y) {
            continue;
        }
        write!(output, "\x1b[{};1H", y + 1).unwrap();
        let mut attributes = None;
        for cell in new.row(y) {
            if attributes != Some(cell.attributes) {
                let fg = ansi(cell.attributes & 15);
                let bg = ansi((cell.attributes >> 4) & 15);
                write!(
                    output,
                    "\x1b[0;{};{}m",
                    if fg < 8 { 30 + fg } else { 90 + fg - 8 },
                    if bg < 8 { 40 + bg } else { 100 + bg - 8 }
                )
                .unwrap();
                attributes = Some(cell.attributes);
            }
            output.push(char::from_u32(u32::from(cell.character)).unwrap());
        }
    }
    output.push_str("\x1b[1;1H\x1b[2 q\x1b[?25h\x1b[0m\x1b[?7h");
}
fn main() {
    run();
}
fn run() {
    println!(
        "| Size | Case | median ns | p95 ns | n | VT bytes | Row baseline bytes | baseline median ns | baseline p95 ns |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|");
    for (columns, rows) in [(80, 25), (120, 40), (240, 80)] {
        for (case, count) in [
            ("one line", 0),
            ("scroll 1", 1),
            ("scroll 25", 25),
            ("redraw", 0),
        ] {
            let mut old = Snapshot::new(columns, rows).unwrap();
            for (i, c) in old.cells.iter_mut().enumerate() {
                c.character = 33 + ((i / usize::from(columns)) % 90) as u16;
            }
            let mut new = old.clone();
            if count > 0 {
                let width = usize::from(columns);
                new.cells.copy_within(count * width.., 0);
                new.cells[(usize::from(rows) - count) * width..].fill(Cell {
                    character: 126,
                    attributes: 7,
                });
            } else if case == "one line" {
                new.cells[usize::from(columns)..2 * usize::from(columns)].fill(Cell {
                    character: 120,
                    attributes: 7,
                });
            } else {
                new.cells.fill(Cell {
                    character: 121,
                    attributes: 0x1E,
                });
            }
            let hints = Hints {
                dy: Some(-i32::try_from(count).unwrap()),
                ..Hints::default()
            };
            let mut diff = Diff::new(4 * 1024 * 1024).unwrap();
            let mut naive = String::with_capacity(4 * 1024 * 1024);
            for _ in 0..20 {
                black_box(diff.emit(Some(&old), &new, hints).unwrap());
                baseline(&old, &new, &mut naive);
            }
            measure(
                columns, rows, case, &old, &new, hints, &mut diff, &mut naive,
            );
        }
    }
}
#[allow(clippy::too_many_arguments)] // Benchmark fixtures and reusable output buffers.
fn measure(
    columns: u16,
    rows: u16,
    case: &str,
    old: &Snapshot,
    new: &Snapshot,
    hints: Hints<'_>,
    diff: &mut Diff,
    naive: &mut String,
) {
    let mut times = Vec::with_capacity(N);
    let mut naive_times = Vec::with_capacity(N);
    let mut bytes = 0;
    for _ in 0..N {
        let start = Instant::now();
        bytes = black_box(
            diff.emit(Some(black_box(old)), black_box(new), hints)
                .unwrap(),
        )
        .len();
        times.push(start.elapsed().as_nanos());
        let start = Instant::now();
        baseline(black_box(old), black_box(new), black_box(&mut *naive));
        naive_times.push(start.elapsed().as_nanos());
    }
    times.sort_unstable();
    naive_times.sort_unstable();
    println!(
        "| {columns}×{rows} | {case} | {} | {} | {N} | {bytes} | {} | {} | {} |",
        times[N / 2],
        times[N * 95 / 100],
        naive.len(),
        naive_times[N / 2],
        naive_times[N * 95 / 100]
    );
}
