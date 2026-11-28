#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_backend_conpty::inbox_prompt_marks::InboxPromptMarks;

fn filter(chunks: &[&[u8]]) -> Vec<u8> {
    let mut filter = InboxPromptMarks::default();
    let mut result = Vec::new();
    let mut output = [0; 10];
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

fn every_split(input: &[u8], expected: &[u8]) {
    for split in 0..=input.len() {
        assert_eq!(
            filter(&[&input[..split], &input[split..]]),
            expected,
            "split at {split}"
        );
    }
    let bytes: Vec<_> = input.chunks(1).collect();
    assert_eq!(filter(&bytes), expected);
}

#[test]
fn semantic_prompt_marks_are_dropped_at_every_split() {
    every_split(
        b"a\x1b]133;A;k=i;click_events=1\x1b\\b\x1b]133;B\x07c\x1b]133;P;k=i\x1b\\d",
        b"abcd",
    );
    // An empty mark ends at once.
    every_split(b"x\x1b]133;\x07y", b"xy");
}

#[test]
fn command_start_and_end_pass_for_command_finish() {
    let marks = b"\x1b]133;C\x1b\\out\x1b]133;D;2\x07\x1b]133;D\x1b\\";
    every_split(marks, marks);
    every_split(
        b"\x1b]133;A\x07$ \x1b]133;C;cmdline_url=ls\x07",
        b"$ \x1b]133;C;cmdline_url=ls\x07",
    );
}

#[test]
fn other_sequences_pass_unchanged() {
    for input in [
        b"\x1b]0;C:\\v7> [\"x\"]\x07".as_slice(),
        b"\x1b]9;9;C:\\v7\x1b\\",
        b"\x1b]13;x\x07",
        b"\x1b]1330;x\x07",
        b"\x1b]133",
        b"\x1b]13",
        b"\x1b[23;26H\x1b[?2026h",
        "\u{2192} list<string>".as_bytes(),
    ] {
        every_split(input, input);
    }
}

#[test]
fn escape_inside_a_mark_ends_it_and_starts_the_next_sequence() {
    // ESC that is not ST ends the OSC string; the escape sequence it begins is kept.
    every_split(b"\x1b]133;A\x1b[Kx", b"\x1b[Kx");
    every_split(b"\x1b]133;A\x1b\x1b]133;B\x07y", b"y");
    // ESC ESC restarts the escape sequence, so the earlier ESC is inert either way.
    every_split(b"\x1b\x1b]133;A\x07w", b"w");
    every_split(b"\x1b\x1b]0;t\x07", b"\x1b]0;t\x07");
    // CAN and SUB abort the string in the VT parser.
    every_split(b"\x1b]133;A\x18z", b"z");
}

#[test]
fn unterminated_prefix_is_flushed_at_end() {
    assert_eq!(filter(&[b"x\x1b]13"]), b"x\x1b]13");
    assert_eq!(filter(&[b"x\x1b]133;"]), b"x\x1b]133;");
}

/// Expand the dump's `\u{XXXX}` escapes.
fn decode(cell: &str) -> String {
    let mut out = String::new();
    let mut rest = cell;
    while let Some(start) = rest.find("\\u{") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find('}').unwrap() + start;
        let code = u32::from_str_radix(&rest[start + 3..end], 16).unwrap();
        out.push(char::from_u32(code).unwrap());
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Rows of a `v7_vt::Terminal::dump`, wide-cell spacers removed.
fn screen_rows(terminal: &v7_vt::Terminal) -> Vec<String> {
    let dump = terminal.dump().unwrap();
    let screen = dump.split("scrollback rows=").next().unwrap();
    screen
        .lines()
        .filter(|line| line.starts_with("row "))
        .map(|line| {
            let mut text = String::new();
            let mut rest = line;
            while let Some(start) = rest.find(" [") {
                rest = &rest[start + 2..];
                let end = rest.find("]:").unwrap();
                let cell = &rest[..end];
                let width = rest.as_bytes()[end + 2];
                rest = &rest[end + 3..];
                if width == b'2' {
                    continue;
                }
                text.push_str(&decode(if cell.is_empty() { " " } else { cell }));
            }
            text.trim_end().to_owned()
        })
        .collect()
}

/// Nushell 0.117 typing `["x"]` under Win10 inbox `ConPTY` (captured with `--diag-output`).
/// Conhost forwards each `OSC 133;A` ahead of the frame that returns the cursor to
/// column 0, so its fresh-line moved every repaint one row down.
#[test]
fn nushell_inbox_replay_keeps_one_prompt_line() {
    let stream = include_bytes!("fixtures/nu-inbox-typing.out");
    let end = stream
        .windows(10)
        .position(|w| w == b"\x1b]133;C\x1b\\\x1b")
        .unwrap();
    let mut terminal = v7_vt::Terminal::new(80, 24).unwrap();
    terminal.write(&filter(&[&stream[..end]]));
    let rows = screen_rows(&terminal);
    let prompts: Vec<_> = rows
        .iter()
        .filter(|row| row.starts_with("C:\\v7\\apps\\fixture> "))
        .collect();
    assert_eq!(prompts, ["C:\\v7\\apps\\fixture> [\"x\"]"], "{rows:#?}");
    assert_eq!(rows[22], "C:\\v7\\apps\\fixture> [\"x\"]");
    // The last frame before Enter removed the type hint below the prompt.
    assert_eq!(rows[23], "");
    assert_eq!(terminal.cursor_position().unwrap(), (25, 22));
}
