#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_backend_conpty::inbox_widths::InboxWidths;
use v7_vt::Terminal;

fn ghostty(point: char) -> u8 {
    v7_vt::codepoint_width(point)
}

fn rewrite(chunks: &[&[u8]]) -> Vec<u8> {
    let mut filter = InboxWidths::new(ghostty);
    let mut result = Vec::new();
    let mut output = [0; InboxWidths::MAX_OUTPUT];
    for chunk in chunks {
        for &byte in *chunk {
            let count = filter.push(byte, &mut output);
            result.extend_from_slice(&output[..count]);
        }
    }
    let count = filter.finish(&mut output);
    result.extend_from_slice(&output[..count]);
    result
}

/// Each cell of one dumped row as (text, wide), where wide is 0 narrow, 1 wide, 2 spacer tail.
fn row_cells(dump: &str, row: usize) -> Vec<(String, u8)> {
    let prefix = format!("row {row} ");
    let line = dump.lines().find(|l| l.starts_with(&prefix)).unwrap();
    let mut cells = Vec::new();
    let mut rest = &line[line.find('[').unwrap()..];
    while let Some(start) = rest.find('[') {
        let end = rest[start..].find("]:").unwrap() + start;
        let escaped = &rest[start + 1..end];
        let mut text = String::new();
        let mut parts = escaped.split("\\u{");
        text.push_str(parts.next().unwrap());
        for part in parts {
            let close = part.find('}').unwrap();
            text.push(char::from_u32(u32::from_str_radix(&part[..close], 16).unwrap()).unwrap());
            text.push_str(&part[close + 1..]);
        }
        let wide = rest.as_bytes()[end + 2] - b'0';
        cells.push((text, wide));
        rest = &rest[end + 3..];
    }
    cells
}

/// Conhost cells from `ReadConsoleOutputW`: (UTF-16 unit, 'L'/'T'/' ').
fn conhost_rows(text: &str) -> Vec<Vec<(u32, char)>> {
    text.lines()
        .skip(1)
        .map(|line| {
            line.split(' ')
                .map(|cell| {
                    let flag = cell.chars().last().filter(|c| matches!(c, 'L' | 'T'));
                    let hex = cell.trim_end_matches(['L', 'T']);
                    (u32::from_str_radix(hex, 16).unwrap(), flag.unwrap_or(' '))
                })
                .collect()
        })
        .collect()
}

/// Whether our cell shows what conhost holds in the same column. Conhost reports a
/// surrogate pair as U+FFFD, and a mark it gave its own cell is a blank filler here.
fn same(ours: &(String, u8), conhost: (u32, char)) -> bool {
    let (text, wide) = ours;
    if conhost.1 == 'T' {
        return *wide == 2;
    }
    let first = text.chars().next().map_or(0x20, u32::from);
    if conhost.0 == 0xFFFD {
        return first > 0xFFFF;
    }
    if char::from_u32(conhost.0).is_some_and(|c| c > '\u{FF}' && ghostty(c) == 0) {
        return first == 0x20 && *wide == 0;
    }
    first == conhost.0
}

fn differing_rows(stream: &[u8]) -> Vec<usize> {
    let conhost = conhost_rows(include_str!("traces/inbox-yazi-nav.conhost.txt"));
    let mut terminal = Terminal::new(80, 24).unwrap();
    terminal.write(stream);
    let dump = terminal.dump().unwrap();
    (0..24)
        .filter(|&row| {
            let ours = row_cells(&dump, row);
            conhost[row]
                .iter()
                .zip(&ours)
                .any(|(&cell, ours)| !same(ours, cell))
        })
        .collect()
}

/// Yazi 26.9.1 on the Windows 10 19045 inbox `ConPTY`, four Down presses, captured from the
/// pseudoconsole output pipe; the conhost rows were read with `ReadConsoleOutputW` at the end.
/// Conhost gave the decomposed `é` (e + U+0301) two cells, so the unfiltered replay put
/// the status bar's `5` one column left of `4/16`, showing `54/16`.
#[test]
fn inbox_yazi_capture_matches_conhost_buffer() {
    let raw = include_bytes!("traces/inbox-yazi-nav.bin");
    assert!(differing_rows(raw).contains(&23));
    // Rows 15 and 16 hold half of a wide character that Yazi overwrote inside conhost;
    // conhost re-emits the whole character there, so no terminal can match those rows.
    assert_eq!(differing_rows(&rewrite(&[raw])), [15, 16]);
}

#[test]
fn contiguous_mark_keeps_its_base_and_fills_conhost_cell() {
    assert_eq!(rewrite(&[b"e\xcc\x81.txt"]), b"e\xcc\x81 .txt");
    assert_eq!(rewrite(&[b"e\x1b[31m\xcc\x81x"]), b"e\x1b[31m\xcc\x81 x");
}

#[test]
fn mark_after_cursor_motion_becomes_a_blank_cell() {
    assert_eq!(rewrite(&[b"e\x1b[1;5H\xcc\x81x"]), b"e\x1b[1;5H x");
    assert_eq!(rewrite(&[b"\r\xcc\x81"]), b"\r ");
}

#[test]
fn split_utf8_and_sequences_pass_through() {
    let stream: &[u8] =
        "\x1b]0;caf\u{e9}\u{301}\x07a\u{1F600}b\u{4E2D}\x1b[38;2;1;2;3m\u{F0219} x".as_bytes();
    let whole = rewrite(&[stream]);
    assert_eq!(whole, stream);
    let bytes: Vec<&[u8]> = stream.chunks(1).collect();
    assert_eq!(rewrite(&bytes), stream);
}

#[test]
fn zero_width_joiner_and_variation_selector_each_take_a_conhost_cell() {
    assert_eq!(
        rewrite(&["\u{2764}\u{FE0F}|".as_bytes()]),
        "\u{2764}\u{FE0F} |".as_bytes()
    );
    assert_eq!(
        rewrite(&["\u{1F468}\u{200D}\u{1F469}".as_bytes()]),
        "\u{1F468}\u{200D} \u{1F469}".as_bytes()
    );
}

#[test]
fn invalid_utf8_is_unchanged() {
    assert_eq!(rewrite(&[b"a\xcc\xff\x80b"]), b"a\xcc\xff\x80b");
    assert_eq!(rewrite(&[b"a\xe4\xb8"]), b"a\xe4\xb8");
}

#[test]
fn conhost_wide_scalars_libghostty_draws_narrow_get_a_filler() {
    // U+302A is a mark conhost draws double width; U+2E9A is unassigned and wide in conhost.
    assert_eq!(
        rewrite(&["a\u{302A}b".as_bytes()]),
        "a\u{302A}  b".as_bytes()
    );
    assert_eq!(rewrite(&["\u{2E9A}b".as_bytes()]), "\u{2E9A} b".as_bytes());
}

#[test]
fn narrow_conhost_emoji_absorbs_the_next_blank() {
    // Conhost gives U+2705 one cell and follows the narrow supplementary U+1F972 with a filler.
    assert_eq!(
        rewrite(&["\u{2705} done".as_bytes()]),
        "\u{2705}done".as_bytes()
    );
    assert_eq!(
        rewrite(&["\u{1F972}\x1b[m x".as_bytes()]),
        "\u{1F972}\x1b[mx".as_bytes()
    );
    assert_eq!(rewrite(&["\u{2705}x ".as_bytes()]), "\u{2705}x ".as_bytes());
    assert_eq!(
        rewrite(&["\u{2705}\x1b[5G y".as_bytes()]),
        "\u{2705}\x1b[5G y".as_bytes()
    );
    assert_eq!(
        rewrite(&["\u{2B50}  x".as_bytes()]),
        "\u{2B50} x".as_bytes()
    );
}
