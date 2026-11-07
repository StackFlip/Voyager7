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
    (1, true, Group::Input, "Application cursor keys"),
    (66, true, Group::Input, "Application keypad"),
    (2004, true, Group::Input, "Bracketed paste"),
    (1004, true, Group::Input, "Focus reporting"),
    (9001, true, Group::Input, "Win32 input"),
    (9, true, Group::Mouse, "X10 mouse"),
    (1000, true, Group::Mouse, "Mouse button reporting"),
    (1002, true, Group::Mouse, "Mouse drag reporting"),
    (1003, true, Group::Mouse, "Mouse motion reporting"),
    (1005, true, Group::Mouse, "UTF-8 mouse format"),
    (1006, true, Group::Mouse, "SGR mouse format"),
    (1015, true, Group::Mouse, "URXVT mouse format"),
    (1016, true, Group::Mouse, "SGR pixel mouse format"),
    (7, true, Group::Display, "Autowrap"),
    (6, true, Group::Display, "Origin mode"),
    (4, false, Group::Display, "Insert mode"),
    (5, true, Group::Display, "Reverse video"),
    (2026, true, Group::Display, "Synchronized output"),
    (1049, true, Group::Display, "Alternate screen (save cursor)"),
    (47, true, Group::Display, "Alternate screen (legacy)"),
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
