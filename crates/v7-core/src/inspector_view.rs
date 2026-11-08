//! Row protocol between the Inspector's data producers and its native view.
//!
//! A sheet is text: one row per line, a one-character kind tag, then fields
//! separated by tabs. The view stores the fields (without the tag) as the row's
//! accessible text and draws them according to the tag. Producers stay portable
//! and testable; the native view never parses debug formatting.
extern crate alloc;
use alloc::{format, string::String};
use core::fmt::Write;

/// Section heading.
pub const HEADING: char = 'H';
/// Name and value.
pub const FIELD: char = 'F';
/// Name and a value shown in a monospace font (codepoints, bytes, paths).
pub const CODE: char = 'C';
/// Name, `#RRGGBB` (drawn with a swatch) and a source description.
pub const COLOR: char = 'K';
/// Name, mode number and On/Off state.
pub const FLAG: char = 'M';
/// Table column titles, each `title:width` with the width in average characters.
pub const COLUMNS: char = 'T';
/// Table row with one field per column.
pub const ROW: char = 'R';
/// Full-width explanatory text.
pub const NOTE: char = 'N';
/// Fields longer than this are cut so a row stays a bounded single line.
const FIELD_CHARS_MAX: usize = 512;

/// A byte count in binary units with the exact count: "388 KiB (397,312 bytes)".
#[must_use]
pub fn bytes(value: usize) -> String {
    let mut exact = String::new();
    let digits = format!("{value}");
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            exact.push(',');
        }
        exact.push(digit);
    }
    let (unit, scale) = match value {
        0..1024 => return format!("{exact} bytes"),
        1024..0x10_0000 => ("KiB", 1024),
        0x10_0000..0x4000_0000 => ("MiB", 0x10_0000),
        _ => ("GiB", 0x4000_0000),
    };
    // Whole units from 100 up or when exact, otherwise one rounded decimal.
    let tenths = (value as u64 * 10 + scale / 2) / scale;
    let size = if tenths >= 1000 || tenths.is_multiple_of(10) {
        format!("{}", (value as u64 + scale / 2) / scale)
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    };
    format!("{size} {unit} ({exact} bytes)")
}

#[derive(Debug, Default)]
pub struct Sheet {
    text: String,
}
impl Sheet {
    #[must_use]
    pub fn into_string(self) -> String {
        self.text
    }
    pub fn heading(&mut self, title: &str) {
        self.line(HEADING, &[title]);
    }
    /// An empty value reads "None", rather than leaving a blank row.
    pub fn field(&mut self, name: &str, value: &str) {
        self.line(
            FIELD,
            &[name, if value.is_empty() { "None" } else { value }],
        );
    }
    pub fn code(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            self.field(name, value);
        } else {
            self.line(CODE, &[name, value]);
        }
    }
    pub fn color(&mut self, name: &str, rgb: [u8; 3], source: &str) {
        let hex = hex(rgb);
        self.line(COLOR, &[name, &hex, source]);
    }
    pub fn flag(&mut self, name: &str, code: &str, on: bool) {
        self.line(FLAG, &[name, code, if on { "On" } else { "Off" }]);
    }
    pub fn note(&mut self, text: &str) {
        self.line(NOTE, &[text]);
    }
    pub fn columns(&mut self, columns: &[&str]) {
        self.line(COLUMNS, columns);
    }
    /// Append preformatted sheet lines, such as a bounded event history.
    pub fn lines<'a>(&mut self, lines: impl Iterator<Item = &'a str>) {
        for line in lines {
            self.text.push_str(line);
            self.text.push('\n');
        }
    }
    fn line(&mut self, kind: char, fields: &[&str]) {
        self.text.push_str(&line(kind, fields));
        self.text.push('\n');
    }
}
/// One sheet line; tabs and line breaks inside a field become spaces.
#[must_use]
pub fn line(kind: char, fields: &[&str]) -> String {
    let mut text = String::new();
    text.push(kind);
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            text.push('\t');
        }
        for character in field.chars().take(FIELD_CHARS_MAX) {
            text.push(if matches!(character, '\t' | '\r' | '\n') {
                ' '
            } else {
                character
            });
        }
    }
    text
}
#[must_use]
pub fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Input,
    Mouse,
    Display,
}
/// Mode number, DEC private (`?`) or ANSI, group and a human name.
pub const MODES: &[(u16, bool, Group, &str)] = &[
    (2, false, Group::Input, "Disable keyboard"),
    (4, false, Group::Display, "Insert mode"),
    (12, false, Group::Input, "Send receive mode"),
    (20, false, Group::Input, "Linefeed"),
    (1, true, Group::Input, "Application cursor keys"),
    (3, true, Group::Display, "132 column"),
    (4, true, Group::Display, "Slow scroll"),
    (5, true, Group::Display, "Reverse video"),
    (6, true, Group::Display, "Origin mode"),
    (7, true, Group::Display, "Autowrap"),
    (8, true, Group::Display, "Autorepeat"),
    (9, true, Group::Mouse, "X10 mouse"),
    (12, true, Group::Display, "Cursor blinking"),
    (25, true, Group::Display, "Cursor visible"),
    (40, true, Group::Display, "Enable mode 3"),
    (45, true, Group::Display, "Reverse wrap"),
    (47, true, Group::Display, "Alternate screen (legacy)"),
    (66, true, Group::Input, "Application keypad"),
    (67, true, Group::Input, "Backarrow key mode"),
    (69, true, Group::Display, "Enable left and right margin"),
    (1000, true, Group::Mouse, "Mouse button reporting"),
    (1002, true, Group::Mouse, "Mouse drag reporting"),
    (1003, true, Group::Mouse, "Mouse motion reporting"),
    (1004, true, Group::Input, "Focus reporting"),
    (1005, true, Group::Mouse, "UTF-8 mouse format"),
    (1006, true, Group::Mouse, "SGR mouse format"),
    (1007, true, Group::Mouse, "Mouse alternate scroll"),
    (1015, true, Group::Mouse, "URXVT mouse format"),
    (1016, true, Group::Mouse, "SGR pixel mouse format"),
    (1035, true, Group::Input, "Ignore keypad with numlock"),
    (1036, true, Group::Input, "Alt esc prefix"),
    (1039, true, Group::Input, "Alt sends escape"),
    (1045, true, Group::Display, "Reverse wrap extended"),
    (1047, true, Group::Display, "Alt screen"),
    (1048, true, Group::Display, "Save cursor"),
    (1049, true, Group::Display, "Alternate screen (save cursor)"),
    (2004, true, Group::Input, "Bracketed paste"),
    (2026, true, Group::Display, "Synchronized output"),
    (2027, true, Group::Display, "Grapheme cluster"),
    (2031, true, Group::Display, "Report color scheme"),
    (2033, true, Group::Display, "Report visibility"),
    (2048, true, Group::Display, "In band size reports"),
    (5522, true, Group::Input, "Kitty paste events"),
    (9001, true, Group::Input, "Win32 input"),
];
#[must_use]
pub fn mode_name(code: u16, private: bool) -> Option<&'static str> {
    MODES
        .iter()
        .find(|(number, dec, _, _)| *number == code && *dec == private)
        .map(|(_, _, _, name)| *name)
}
/// `?2004` for DEC private modes, `4` for ANSI modes.
#[must_use]
pub fn mode_code(code: u16, private: bool) -> String {
    if private {
        format!("?{code}")
    } else {
        format!("{code}")
    }
}
/// Kitty keyboard protocol progressive-enhancement flags in words.
#[must_use]
pub fn kitty_flags(flags: u8) -> String {
    if flags == 0 {
        return String::from("Off");
    }
    let mut text = String::new();
    for (bit, name) in [
        (1, "disambiguate"),
        (2, "event types"),
        (4, "alternate keys"),
        (8, "all keys as escapes"),
        (16, "associated text"),
    ] {
        if flags & bit != 0 {
            if !text.is_empty() {
                text.push_str(", ");
            }
            text.push_str(name);
        }
    }
    let _ = write!(text, " ({flags})");
    text
}
#[must_use]
pub fn underline(style: i32) -> &'static str {
    match style {
        0 => "None",
        1 => "Single",
        2 => "Double",
        3 => "Curly",
        4 => "Dotted",
        5 => "Dashed",
        _ => "Other",
    }
}
/// Ghostty's packed cell width tag in words.
#[must_use]
pub fn cell_width(tag: u32) -> &'static str {
    match tag {
        0 => "Narrow, 1 column",
        1 => "Wide, 2 columns",
        2 => "Spacer after a wide character",
        3 => "Spacer before a wrapped wide character",
        _ => "Unknown",
    }
}
#[must_use]
pub fn yes_no(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}
/// Relative capture time in seconds with millisecond precision.
#[must_use]
pub fn seconds(millis: u64) -> String {
    format!("{}.{:03}", millis / 1000, millis % 1000)
}

#[cfg(test)]
mod byte_tests {
    #[test]
    fn binary_units_with_exact_count() {
        assert_eq!(super::bytes(0), "0 bytes");
        assert_eq!(super::bytes(1023), "1,023 bytes");
        assert_eq!(super::bytes(397_312), "388 KiB (397,312 bytes)");
        assert_eq!(super::bytes(1536), "1.5 KiB (1,536 bytes)");
        assert_eq!(super::bytes(1_048_575), "1024 KiB (1,048,575 bytes)");
        assert_eq!(super::bytes(5_767_168), "5.5 MiB (5,767,168 bytes)");
        assert_eq!(super::bytes(3 << 30), "3 GiB (3,221,225,472 bytes)");
    }
}
#[cfg(test)]
mod mode_inventory_tests {
    #[test]
    fn covers_pinned_upstream_mode_table() {
        let source = include_str!("../../../vendor/ghostty/src/terminal/modes.zig");
        let table = source
            .split("const entries: []const ModeEntry = &.{")
            .nth(1)
            .unwrap()
            .split("\n};")
            .next()
            .unwrap();
        let mut count = 0;
        for line in table.lines().filter(|l| l.contains(".name =")) {
            let value: u16 = line
                .split(".value = ")
                .nth(1)
                .unwrap()
                .split([',', ' '])
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let private = !line.contains(".ansi = true");
            assert!(super::MODES.iter().any(|m| m.0 == value && m.1 == private));
            count += 1;
        }
        assert_eq!(super::MODES.len(), count + 1); // Voyager7's 9001 observer.
    }
}
