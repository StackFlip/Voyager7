use crate::{Error, Terminal, check, ffi};
use alloc::{format, string::String, vec};
use core::{fmt::Write, ptr};
fn append(out: &mut String, args: core::fmt::Arguments<'_>) -> Result<(), Error> {
    out.write_fmt(args).map_err(|_| Error(-1))
}
fn escaped(out: &mut String, point: u32) -> Result<(), Error> {
    if (32..=126).contains(&point) && ![92, 91, 93, 34].contains(&point) {
        out.push(char::from_u32(point).ok_or(Error(-1))?);
    } else {
        append(out, format_args!("\\u{{{point:04X}}}"))?;
    }
    Ok(())
}
fn color(color: &ffi::AlignedColor) -> String {
    match color.tag {
        0 => String::from("default"),
        1 => format!("p{}", color.value.first().copied().unwrap_or_default()),
        2 => {
            let [r, g, b, ..] = color.value;
            format!("#{r:02X}{g:02X}{b:02X}")
        }
        _ => {
            assert!(color.tag <= 2);
            String::new()
        }
    }
}
fn style_key(style: &ffi::Style) -> String {
    format!(
        "fg={} bg={} ul-color={} bold={} italic={} faint={} blink={} reverse={} invisible={} strike={} overline={} underline={}",
        color(&style.foreground),
        color(&style.background),
        color(&style.underline_color),
        u8::from(style.bold),
        u8::from(style.italic),
        u8::from(style.faint),
        u8::from(style.blink),
        u8::from(style.inverse),
        u8::from(style.invisible),
        u8::from(style.strike),
        u8::from(style.overline),
        style.underline
    )
}
fn style() -> ffi::Style {
    ffi::Style {
        size: size_of::<ffi::Style>(),
        ..ffi::Style::default()
    }
}
pub fn dump(terminal: &Terminal) -> Result<String, Error> {
    let (mut cols, mut rows, mut x, mut y) = (0_u16, 0_u16, 0_u16, 0_u16);
    let (mut pending, mut visible, mut screen) = (false, false, 0_u32);
    let mut title = ffi::StringView::default();
    let mut cursor = style();
    // SAFETY: Each literal key matches the exact output type in terminal.h.
    unsafe {
        terminal.get(1, &mut cols)?;
        terminal.get(2, &mut rows)?;
        terminal.get(3, &mut x)?;
        terminal.get(4, &mut y)?;
        terminal.get(5, &mut pending)?;
        terminal.get(6, &mut screen)?;
        terminal.get(7, &mut visible)?;
        terminal.get(10, &mut cursor)?;
        terminal.get(12, &mut title)?;
    }
    let mut out = format!(
        "VT-HARNESS 2\nsize {cols} {rows}\nscreen {screen}\ncursor {x} {y} pending-wrap={} visible={}\ncursor-style {}\ntitle \"",
        u8::from(pending),
        u8::from(visible),
        style_key(&cursor)
    );
    if title.len > 0 {
        // SAFETY: The title is readable until mutation; terminal remains immutably borrowed.
        for byte in unsafe { core::slice::from_raw_parts(title.pointer, title.len) } {
            escaped(&mut out, u32::from(*byte))?;
        }
    }
    out.push_str("\"\n");
    for (name, mode) in MODES {
        let mut mode = ffi::Mode {
            mode: *mode,
            value: false,
        };
        // SAFETY: MODE (37) expects an initialized Mode structure.
        unsafe {
            terminal.get(37, &mut mode)?;
        }
        append(
            &mut out,
            format_args!("mode {name} {}\n", u8::from(mode.value)),
        )?;
    }
    dump_rows(terminal, &mut out, 0, cols, u32::from(rows))?;
    let mut history = 0_usize;
    // SAFETY: SCROLLBACK_ROWS (15) writes size_t.
    unsafe {
        terminal.get(15, &mut history)?;
    }
    append(&mut out, format_args!("scrollback rows={history}\n"))?;
    dump_rows(
        terminal,
        &mut out,
        3,
        cols,
        u32::try_from(history).map_err(|_| Error(-1))?,
    )?;
    out.push_str("inactive-screen unavailable public-api\nsaved-cursor unavailable public-api\n");
    Ok(out)
}
fn reference(terminal: &Terminal, tag: u32, x: u16, y: u32) -> Result<ffi::GridRef, Error> {
    let mut reference = ffi::GridRef {
        size: size_of::<ffi::GridRef>(),
        ..ffi::GridRef::default()
    };
    let mut coordinate = ffi::Coordinate { padding: [0; 2] };
    coordinate.coordinate = ffi::Position { x, y };
    // SAFETY: The terminal is live, point has the C layout, and output has its required size.
    unsafe {
        check(ffi::ghostty_terminal_grid_ref(
            terminal.raw,
            ffi::Point {
                tag,
                value: coordinate,
            },
            &raw mut reference,
        ))?;
    }
    Ok(reference)
}
fn cell_style(reference: &ffi::GridRef) -> Result<String, Error> {
    let mut style = style();
    let (mut cell, mut tag) = (0_u64, 0_u32);
    // SAFETY: Reference is live under the terminal borrow. Keys match u32/u8/RGB outputs.
    unsafe {
        check(ffi::ghostty_grid_ref_style(reference, &raw mut style))?;
        check(ffi::ghostty_grid_ref_cell(reference, &raw mut cell))?;
        check(ffi::ghostty_cell_get(
            cell,
            2,
            ptr::from_mut(&mut tag).cast(),
        ))?;
        if tag == 2 || tag == 3 {
            style.background.tag = tag - 1;
            check(ffi::ghostty_cell_get(
                cell,
                if tag == 2 { 10 } else { 11 },
                style.background.value.as_mut_ptr().cast(),
            ))?;
        }
    }
    Ok(style_key(&style))
}
fn dump_cell(out: &mut String, reference: &ffi::GridRef) -> Result<(), Error> {
    let (mut cell, mut wide, mut count) = (0_u64, 0_u32, 0_usize);
    let mut small = [0_u32; 16];
    // SAFETY: Reference stays valid; all output types and buffer lengths match the C ABI.
    unsafe {
        check(ffi::ghostty_grid_ref_cell(reference, &raw mut cell))?;
        check(ffi::ghostty_cell_get(
            cell,
            3,
            ptr::from_mut(&mut wide).cast(),
        ))?;
        let result = ffi::ghostty_grid_ref_graphemes(
            reference,
            small.as_mut_ptr(),
            small.len(),
            &raw mut count,
        );
        out.push('[');
        if result == -3 {
            let mut points = vec![0_u32; count];
            check(ffi::ghostty_grid_ref_graphemes(
                reference,
                points.as_mut_ptr(),
                points.len(),
                &raw mut count,
            ))?;
            for point in points {
                escaped(out, point)?;
            }
        } else {
            check(result)?;
            for point in small.get(..count).ok_or(Error(-1))? {
                escaped(out, *point)?;
            }
        }
    }
    append(out, format_args!("]:{wide}"))
}
fn dump_rows(
    terminal: &Terminal,
    out: &mut String,
    tag: u32,
    cols: u16,
    rows: u32,
) -> Result<(), Error> {
    for y in 0..rows {
        let first = reference(terminal, tag, 0, y)?;
        let (mut row, mut wrap, mut continuation) = (0_u64, false, false);
        // SAFETY: Row is read under a live immutable terminal borrow; WRAP writes bool.
        unsafe {
            check(ffi::ghostty_grid_ref_row(&raw const first, &raw mut row))?;
            check(ffi::ghostty_row_get(
                row,
                1,
                ptr::from_mut(&mut wrap).cast(),
            ))?;
        }
        // SAFETY: Row key 2 writes a bool under the same immutable borrow.
        unsafe {
            check(ffi::ghostty_row_get(
                row,
                2,
                ptr::from_mut(&mut continuation).cast(),
            ))?;
        }
        append(
            out,
            format_args!(
                "row {y} wrap={} continuation={} ",
                u8::from(wrap),
                u8::from(continuation)
            ),
        )?;
        for x in 0..cols {
            if x > 0 {
                out.push(' ');
            }
            dump_cell(out, &reference(terminal, tag, x, y)?)?;
        }
        out.push('\n');
        let (mut previous, mut start) = (String::new(), 0);
        for x in 0..cols {
            let key = cell_style(&reference(terminal, tag, x, y)?)?;
            if x > 0 && previous != key {
                append(
                    out,
                    format_args!("style {y} {start}..{} {previous}\n", x - 1),
                )?;
                start = x;
            }
            previous = key;
        }
        append(
            out,
            format_args!("style {y} {start}..{} {previous}\n", cols - 1),
        )?;
    }
    Ok(())
}

const MODES: &[(&str, u16)] = &[
    ("GHOSTTY_MODE_KAM", 32770),
    ("GHOSTTY_MODE_INSERT", 32772),
    ("GHOSTTY_MODE_SRM", 32780),
    ("GHOSTTY_MODE_LINEFEED", 32788),
    ("GHOSTTY_MODE_DECCKM", 1),
    ("GHOSTTY_MODE_132_COLUMN", 3),
    ("GHOSTTY_MODE_SLOW_SCROLL", 4),
    ("GHOSTTY_MODE_REVERSE_COLORS", 5),
    ("GHOSTTY_MODE_ORIGIN", 6),
    ("GHOSTTY_MODE_WRAPAROUND", 7),
    ("GHOSTTY_MODE_AUTOREPEAT", 8),
    ("GHOSTTY_MODE_X10_MOUSE", 9),
    ("GHOSTTY_MODE_CURSOR_BLINKING", 12),
    ("GHOSTTY_MODE_CURSOR_VISIBLE", 25),
    ("GHOSTTY_MODE_ENABLE_MODE_3", 40),
    ("GHOSTTY_MODE_REVERSE_WRAP", 45),
    ("GHOSTTY_MODE_ALT_SCREEN_LEGACY", 47),
    ("GHOSTTY_MODE_KEYPAD_KEYS", 66),
    ("GHOSTTY_MODE_BACKARROW_KEY_MODE", 67),
    ("GHOSTTY_MODE_LEFT_RIGHT_MARGIN", 69),
    ("GHOSTTY_MODE_NORMAL_MOUSE", 1000),
    ("GHOSTTY_MODE_BUTTON_MOUSE", 1002),
    ("GHOSTTY_MODE_ANY_MOUSE", 1003),
    ("GHOSTTY_MODE_FOCUS_EVENT", 1004),
    ("GHOSTTY_MODE_UTF8_MOUSE", 1005),
    ("GHOSTTY_MODE_SGR_MOUSE", 1006),
    ("GHOSTTY_MODE_ALT_SCROLL", 1007),
    ("GHOSTTY_MODE_URXVT_MOUSE", 1015),
    ("GHOSTTY_MODE_SGR_PIXELS_MOUSE", 1016),
    ("GHOSTTY_MODE_NUMLOCK_KEYPAD", 1035),
    ("GHOSTTY_MODE_ALT_ESC_PREFIX", 1036),
    ("GHOSTTY_MODE_ALT_SENDS_ESC", 1039),
    ("GHOSTTY_MODE_REVERSE_WRAP_EXT", 1045),
    ("GHOSTTY_MODE_ALT_SCREEN", 1047),
    ("GHOSTTY_MODE_SAVE_CURSOR", 1048),
    ("GHOSTTY_MODE_ALT_SCREEN_SAVE", 1049),
    ("GHOSTTY_MODE_BRACKETED_PASTE", 2004),
    ("GHOSTTY_MODE_SYNC_OUTPUT", 2026),
    ("GHOSTTY_MODE_GRAPHEME_CLUSTER", 2027),
    ("GHOSTTY_MODE_COLOR_SCHEME_REPORT", 2031),
    ("GHOSTTY_MODE_VISIBILITY_REPORT", 2033),
    ("GHOSTTY_MODE_IN_BAND_RESIZE", 2048),
    ("GHOSTTY_MODE_PASTE_EVENTS", 5522),
];
