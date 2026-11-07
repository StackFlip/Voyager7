//! Bounded, incremental diagnostic histories, created only on explicit opt-in.
extern crate alloc;
use alloc::{collections::VecDeque, format, string::String, vec::Vec};
use core::fmt::Write;
#[derive(Debug, Default)]
pub struct History {
    pub paused: bool,
    entries: VecDeque<String>,
    pending: Vec<u8>,
    string: bool,
}
impl History {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.pending.clear();
        self.string = false;
    }
    pub fn record(&mut self, line: String) {
        if self.paused {
            return;
        }
        self.entries.push_back(if line.len() <= 8192 {
            line
        } else {
            line.chars().take(2048).collect()
        });
        while self.entries.len() > 100
            || self.entries.iter().map(String::len).sum::<usize>() > 65536
        {
            self.entries.pop_front();
        }
    }
    #[must_use]
    pub fn text(&self) -> String {
        self.entries
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\r\n")
    }
    /// Retained sheet lines, oldest first.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(String::as_str)
    }
    pub fn receive(&mut self, bytes: &[u8], millis: u64) {
        if self.paused {
            return;
        }
        let time = crate::inspector_view::seconds(millis);
        let mut run = 0..0;
        for (index, &b) in bytes.iter().enumerate() {
            if self.pending.is_empty() && b >= 32 && b != 127 {
                if run.is_empty() {
                    run = index..index;
                }
                run.end = index + 1;
                continue;
            }
            self.printable(&time, bytes.get(run.clone()).unwrap_or_default());
            run = 0..0;
            if self.pending.is_empty() && b != 27 {
                self.record(row(&time, &control(b), &escaped(&[b])));
                continue;
            }
            self.pending.push(b);
            if self.pending.len() == 2 {
                self.string = matches!(b, b']' | b'P' | b'_' | b'^' | b'X');
            }
            if self.complete(b) || self.pending.len() >= 1024 {
                let line = row(&time, &decode(&self.pending), &escaped(&self.pending));
                self.record(line);
                self.pending.clear();
                self.string = false;
            }
        }
        self.printable(&time, bytes.get(run).unwrap_or_default());
    }
    fn complete(&self, b: u8) -> bool {
        let n = self.pending.len();
        if self.string {
            b == 7 || self.pending.ends_with(b"\x1b\\") || matches!(b, 24 | 26)
        } else if self.pending.get(1) == Some(&b'[') {
            n > 2 && (0x40..=0x7e).contains(&b)
        } else {
            n >= 2
        }
    }
    fn printable(&mut self, time: &str, text: &[u8]) {
        if !text.is_empty() {
            let unit = if text.len() == 1 { "byte" } else { "bytes" };
            let decoded = format!("Text ({} {unit})", text.len());
            self.record(row(time, &decoded, &escaped(text)));
        }
    }
}
/// Columns of the Terminal I/O table.
/// Each column is `title:width` in average characters; `m` marks monospace.
pub const IO_COLUMNS: [&str; 4] = ["Time (s):7m", "Dir:4", "Decoded:30", "Bytes:30m"];
/// Columns of the Keyboard table.
pub const KEY_COLUMNS: [&str; 8] = [
    "Time (s):7m",
    "Event:6",
    "Key:17",
    "Modifiers:10",
    "Text:4",
    "Action:12",
    "Encoding:11",
    "Bytes:14m",
];
fn row(time: &str, decoded: &str, bytes: &str) -> String {
    crate::inspector_view::line(crate::inspector_view::ROW, &[time, "RX", decoded, bytes])
}
fn control(byte: u8) -> String {
    let name = match byte {
        7 => "BEL · Bell",
        8 => "BS · Backspace",
        9 => "HT · Tab",
        10 => "LF · Line feed",
        11 => "VT · Vertical tab",
        12 => "FF · Form feed",
        13 => "CR · Carriage return",
        14 => "SO · Shift out",
        15 => "SI · Shift in",
        127 => "DEL · Delete",
        _ => return format!("C0 {byte:02X}"),
    };
    String::from(name)
}
/// Bytes as typed: `ESC` for escape, caret notation for other controls, at most 96 characters.
#[must_use]
pub fn escaped(bytes: &[u8]) -> String {
    let mut text = String::new();
    for character in String::from_utf8_lossy(bytes).chars() {
        if text.chars().count() >= 96 {
            text.push('…');
            break;
        }
        match u32::from(character) {
            27 => text.push_str("ESC"),
            code @ 0..32 => {
                text.push('^');
                text.push(char::from_u32(code + 64).unwrap_or('?'));
            }
            127 => text.push_str("^?"),
            _ => text.push(character),
        }
    }
    text
}
const CSI_NAMES: &[(char, &str, &str)] = &[
    ('@', "ICH", "Insert characters"),
    ('A', "CUU", "Cursor up"),
    ('B', "CUD", "Cursor down"),
    ('C', "CUF", "Cursor forward"),
    ('D', "CUB", "Cursor back"),
    ('E', "CNL", "Cursor next line"),
    ('F', "CPL", "Cursor previous line"),
    ('G', "CHA", "Cursor column"),
    ('H', "CUP", "Cursor position"),
    ('J', "ED", "Erase in display"),
    ('K', "EL", "Erase in line"),
    ('L', "IL", "Insert lines"),
    ('M', "DL", "Delete lines"),
    ('P', "DCH", "Delete characters"),
    ('S', "SU", "Scroll up"),
    ('T', "SD", "Scroll down"),
    ('X', "ECH", "Erase characters"),
    ('c', "DA", "Device attributes"),
    ('d', "VPA", "Cursor row"),
    ('f', "HVP", "Cursor position"),
    ('n', "DSR", "Device status report"),
    ('r', "DECSTBM", "Scroll region"),
];
#[must_use]
pub fn decode(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    if let Some(csi) = s.strip_prefix("\x1b[") {
        return decode_csi(csi);
    }
    if let Some(osc) = s.strip_prefix("\x1b]") {
        let body = osc.trim_end_matches('\x07').trim_end_matches("\x1b\\");
        let name = match body.split(';').next().unwrap_or("") {
            "0" | "2" => " · Window title",
            "1" => " · Icon title",
            "4" => " · Palette color",
            "7" => " · Working directory",
            "8" => " · Hyperlink",
            "10" | "11" | "12" => " · Dynamic color",
            "52" => " · Clipboard",
            "133" => " · Shell integration",
            _ => "",
        };
        return format!("OSC {}{name}", body.escape_debug());
    }
    let name = match s.as_ref() {
        "\x1b7" => "DECSC · Save cursor",
        "\x1b8" => "DECRC · Restore cursor",
        "\x1bc" => "RIS · Full reset",
        "\x1b=" => "DECKPAM · Application keypad",
        "\x1b>" => "DECKPNM · Normal keypad",
        "\x1bD" => "IND · Index",
        "\x1bE" => "NEL · Next line",
        "\x1bM" => "RI · Reverse index",
        _ => return format!("{}", s.escape_debug()),
    };
    String::from(name)
}
fn decode_csi(csi: &str) -> String {
    let Some(last) = csi.chars().last() else {
        return String::from("CSI");
    };
    let body = csi.get(..csi.len() - last.len_utf8()).unwrap_or("");
    if let Some(p) = body.strip_prefix('?')
        && matches!(last, 'h' | 'l')
    {
        let verb = if last == 'h' { "DECSET" } else { "DECRST" };
        return with_mode(format!("{verb} {p}"), p, true);
    }
    if matches!(last, 'h' | 'l') && body.bytes().all(|b| b.is_ascii_digit() || b == b';') {
        let verb = if last == 'h' { "SM" } else { "RM" };
        return with_mode(format!("{verb} {body}"), body, false);
    }
    if last == 'm'
        && body
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b';' || b == b':')
    {
        return format!("SGR {}", if body.is_empty() { "0" } else { body });
    }
    let plain = body.bytes().all(|b| b.is_ascii_digit() || b == b';');
    if plain && let Some((_, mnemonic, name)) = CSI_NAMES.iter().find(|(f, _, _)| *f == last) {
        let space = if body.is_empty() { "" } else { " " };
        return format!("{mnemonic}{space}{body} · {name}");
    }
    format!("CSI {}", csi.escape_debug())
}
fn with_mode(mut text: String, parameter: &str, private: bool) -> String {
    if let Ok(code) = parameter.parse::<u16>()
        && let Some(name) = crate::inspector_view::mode_name(code, private)
    {
        text.push_str(" · ");
        text.push_str(name);
    }
    text
}
/// One Keyboard table row without its time column; see `KEY_COLUMNS`.
#[must_use]
pub fn key_line(
    key: crate::input::WindowsKey<'_>,
    matched: &str,
    encoding: &str,
    bytes: &[u8],
) -> String {
    let event = crate::input::translate(key);
    let mut hex = String::new();
    for b in bytes {
        if !hex.is_empty() {
            hex.push(' ');
        }
        let _ = write!(hex, "{b:02X}");
    }
    let action = match key.action {
        crate::input::Action::Press => "Press",
        crate::input::Action::Release => "Release",
        crate::input::Action::Repeat => "Repeat",
    };
    let code = event.key.code();
    let physical = format!(
        "{} (VK {:02X}, scan {:02X})",
        crate::bindings::key_name(event.key).map_or_else(|| format!("key {code}"), String::from),
        key.virtual_key,
        key.scan_code
    );
    let text = escaped(event.text.as_bytes());
    let fields = [
        action,
        &physical,
        &modifiers(key.modifiers),
        if text.is_empty() { "—" } else { &text },
        if matched.is_empty() { "—" } else { matched },
        encoding,
        if hex.is_empty() { "—" } else { &hex },
    ];
    let mut line = String::new();
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            line.push('\t');
        }
        line.push_str(field);
    }
    line
}
fn modifiers(state: crate::input::Modifiers) -> String {
    use crate::input::Sides;
    let mut text = String::new();
    let mut add = |name: &str| {
        if !text.is_empty() {
            text.push('+');
        }
        text.push_str(name);
    };
    for (sides, left, right, both) in [
        (state.ctrl, "LCtrl", "RCtrl", "Ctrl"),
        (state.shift, "LShift", "RShift", "Shift"),
        (state.alt, "LAlt", "RAlt", "Alt"),
        (state.win, "LWin", "RWin", "Win"),
    ] {
        match sides {
            Sides::None => {}
            Sides::Left => add(left),
            Sides::Right => add(right),
            Sides::Both => add(both),
        }
    }
    if state.altgr {
        add("AltGr");
    }
    if text.is_empty() {
        text.push('—');
    }
    text
}
