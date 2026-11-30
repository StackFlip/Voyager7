//! Ghostty-compatible local selection and pointer preferences.
extern crate alloc;
use alloc::string::{String, ToString};
pub const KEYS: &[&str] = &[
    "selection-clear-on-typing",
    "selection-clear-on-copy",
    "selection-word-chars",
    "mouse-reporting",
    "mouse-shift-capture",
    "mouse-scroll-multiplier",
    "copy-on-select",
    "clipboard-trim-trailing-spaces",
    "clipboard-paste-protection",
    "clipboard-paste-bracketed-safe",
    "right-click-action",
    "clipboard-read",
    "clipboard-write",
    "clipboard-write-limit-bytes",
    "link-url",
    "link-osc8",
    "link-previews",
    PASTE_TRIM,
];
/// Windows Terminal's `trimPaste` and `ConEmu`'s `isAutoTrimSingleLine`:
/// a paste of one line and the line break after it drops the break, so a
/// copied command does not run at once. Ghostty has no such key.
pub const PASTE_TRIM: &str = "v7-clipboard-paste-trim";
// Independent user preferences, not mutually exclusive states.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct Interaction {
    pub clipboard_read: String,
    pub clipboard_write: String,
    pub clipboard_limit: usize,
    pub clear_typing: bool,
    pub clear_copy: bool,
    pub boundaries: String,
    pub reporting: bool,
    pub shift_capture: String,
    pub discrete: f64,
    pub precision: f64,
    pub copy_select: bool,
    /// `copy-on-select = clipboard` or `both`: Ghostty writes the standard
    /// clipboard, so it shows the copy toast. Ghostty's `true` targets the
    /// selection clipboard, which Windows lacks; Voyager7 copies to the system
    /// clipboard without a toast.
    pub copy_select_standard: bool,
    pub trim: bool,
    pub paste_protection: bool,
    pub bracketed_safe: bool,
    /// `v7-clipboard-paste-trim` ([`PASTE_TRIM`], [`trim_single_line`]).
    pub paste_trim: bool,
    pub right_click: String,
    /// `link-url`, `link-osc8`: Ctrl+hover finds URLs, OSC 8 hyperlinks.
    pub link_url: bool,
    pub link_osc8: bool,
    /// `link-previews`: a hovered link shows its target.
    pub link_previews: crate::link::Previews,
}
impl Default for Interaction {
    fn default() -> Self {
        Self {
            clipboard_read: "ask".into(),
            clipboard_write: "allow".into(),
            clipboard_limit: 64 * 1024 * 1024,
            clear_typing: true,
            clear_copy: false,
            boundaries: "\t '\"│`|:;,()[]{}<>$".into(),
            reporting: true,
            shift_capture: "false".into(),
            discrete: 3.0,
            precision: 1.0,
            copy_select: false,
            copy_select_standard: false,
            trim: true,
            paste_protection: true,
            bracketed_safe: true,
            paste_trim: true,
            right_click: "context-menu".into(),
            link_url: true,
            link_osc8: true,
            link_previews: crate::link::Previews::All,
        }
    }
}
impl Interaction {
    /// Returns false for an invalid value, preserving the previous value.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        if key.starts_with("clipboard-")
            && [
                "clipboard-read",
                "clipboard-write",
                "clipboard-write-limit-bytes",
            ]
            .contains(&key)
        {
            return self.clipboard(key, value);
        }
        if key == "link-previews" {
            let Some(previews) = crate::link::Previews::parse(value) else {
                return false;
            };
            self.link_previews = previews;
            return true;
        }
        if key == "selection-word-chars" {
            self.boundaries = if value.is_empty() {
                Self::default().boundaries
            } else {
                let Some(parsed) = boundaries(value) else {
                    return false;
                };
                parsed
            };
            return true;
        }
        self.set_other(key, value)
    }
    #[allow(clippy::too_many_lines)] // One table of keys and their values.
    fn set_other(&mut self, key: &str, value: &str) -> bool {
        if key == "mouse-scroll-multiplier" {
            return self.multiplier(value);
        }
        let defaults = Self::default();
        let boolean = match value {
            "1" | "t" | "T" | "true" => Some(true),
            "0" | "f" | "F" | "false" => Some(false),
            _ => None,
        };
        macro_rules! boolean {
            ($field:ident) => {{
                let Some(value) = (if value.is_empty() {
                    Some(defaults.$field)
                } else {
                    boolean
                }) else {
                    return false;
                };
                self.$field = value;
            }};
        }
        match key {
            "selection-clear-on-typing" => boolean!(clear_typing),
            "selection-clear-on-copy" => boolean!(clear_copy),
            "mouse-reporting" => boolean!(reporting),
            "clipboard-trim-trailing-spaces" => boolean!(trim),
            "clipboard-paste-protection" => boolean!(paste_protection),
            "clipboard-paste-bracketed-safe" => boolean!(bracketed_safe),
            PASTE_TRIM => boolean!(paste_trim),
            "link-url" => boolean!(link_url),
            "link-osc8" => boolean!(link_osc8),
            "mouse-shift-capture" => {
                if !["", "false", "true", "always", "never"].contains(&value) {
                    return false;
                }
                self.shift_capture = if value.is_empty() {
                    defaults.shift_capture
                } else {
                    value.to_string()
                };
            }
            "copy-on-select" => {
                self.copy_select = match value {
                    "clipboard" | "true" | "both" => true,
                    "" | "none" | "false" | "primary" => false,
                    _ => return false,
                };
                self.copy_select_standard = matches!(value, "clipboard" | "both");
            }
            "right-click-action" => {
                if ![
                    "",
                    "copy",
                    "paste",
                    "copy-or-paste",
                    "ignore",
                    "context-menu",
                ]
                .contains(&value)
                {
                    return false;
                }
                self.right_click = if value.is_empty() {
                    defaults.right_click
                } else {
                    value.to_string()
                };
            }
            _ => return false,
        }
        true
    }
    fn clipboard(&mut self, key: &str, value: &str) -> bool {
        if key == "clipboard-write-limit-bytes" {
            self.clipboard_limit = match value {
                "" => 64 * 1024 * 1024,
                "unlimited" => usize::MAX,
                _ => match integer_limit(value) {
                    Some(v) => v,
                    None => return false,
                },
            };
        } else {
            let value = if value.is_empty() {
                if key == "clipboard-read" {
                    "ask"
                } else {
                    "allow"
                }
            } else {
                value
            };
            if !["ask", "allow", "deny"].contains(&value) {
                return false;
            }
            if key == "clipboard-read" {
                self.clipboard_read = value.into();
            } else {
                self.clipboard_write = value.into();
            }
        }
        true
    }
    fn multiplier(&mut self, value: &str) -> bool {
        if value.is_empty() {
            self.precision = 1.0;
            self.discrete = 3.0;
            return true;
        }
        let (mut precision, mut discrete) = (self.precision, self.discrete);
        for item in value.split(',') {
            let (key, value) = item.split_once(':').unwrap_or(("both", item));
            let value = value.trim();
            let quoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
            let decoded = match quoted {
                Some(v) => match boundaries(v) {
                    Some(v) => Some(v),
                    None => return false,
                },
                None => None,
            };
            let Some(number) = crate::number::float(decoded.as_deref().unwrap_or(value)) else {
                return false;
            };
            if !number.is_finite() {
                return false;
            }
            let number = number.clamp(0.01, 10_000.0);
            match key.trim() {
                "precision" => precision = number,
                "discrete" => discrete = number,
                "both" => {
                    precision = number;
                    discrete = number;
                }
                _ => return false,
            }
        }
        self.precision = precision;
        self.discrete = discrete;
        true
    }
    #[must_use]
    pub fn capture_shift(&self, requested: bool) -> bool {
        match self.shift_capture.as_str() {
            "always" => true,
            "never" => false,
            "true" => !requested,
            _ => requested,
        }
    }
    #[must_use]
    pub fn unsafe_paste(&self, text: &[u8], bracketed: bool) -> bool {
        if self.paste_protection && text.windows(6).any(|w| w == b"\x1b[201~") {
            return true;
        }
        self.paste_protection
            && !(bracketed && self.bracketed_safe)
            && text.iter().any(|b| *b == b'\n' || *b == b'\r')
    }
}

/// The paste of `text` with [`PASTE_TRIM`]: when the text is one line
/// followed only by whitespace that holds a line break (`cmd\r\n`), the
/// line alone, its own trailing spaces kept; any other text unchanged. It
/// runs before paste protection and bracketed paste, so a trimmed line
/// needs no confirmation and is pasted (bracketed or not) without its break.
#[must_use]
pub fn trim_single_line(text: &[u8]) -> &[u8] {
    let breaks = |b: &u8| *b == b'\n' || *b == b'\r';
    let Some(last) = text.iter().rposition(|b| !b.is_ascii_whitespace()) else {
        return text;
    };
    let (line, tail) = text.split_at(last + 1);
    if line.iter().any(breaks) || !tail.iter().any(breaks) {
        return text;
    }
    let keep = tail.iter().position(breaks).unwrap_or(0);
    text.get(..line.len() + keep).unwrap_or(text)
}

/// Ghostty's heading for the paste confirmation.
pub const PASTE_WARNING_TITLE: &str = "Warning: Potentially Unsafe Paste";
/// Ghostty's warning body, a bounded preview of `text`, and the question.
#[must_use]
pub fn paste_confirmation(text: &[u8]) -> String {
    const LINES: usize = 12;
    const COLUMNS: usize = 100;
    let mut message = String::from(
        "Pasting this text into the terminal may be dangerous as it looks like some \
         commands may be executed.\n\n",
    );
    let text = String::from_utf8_lossy(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: alloc::vec::Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    for line in lines.iter().take(LINES) {
        for (columns, character) in line.chars().enumerate() {
            if columns == COLUMNS {
                message.push('…');
                break;
            }
            match character {
                '\t' => message.push_str("    "),
                '\x7f' => message.push_str("^?"),
                c if u32::from(c) < 0x20 => {
                    message.push('^');
                    message.push(char::from(b'@' + c as u8));
                }
                c => message.push(c),
            }
        }
        message.push('\n');
    }
    if lines.len() > LINES {
        let _ = core::fmt::Write::write_fmt(
            &mut message,
            format_args!("({} more lines)\n", lines.len() - LINES),
        );
    }
    message.push_str("\nPaste it anyway?");
    message
}

fn boundaries(value: &str) -> Option<String> {
    let mut output = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            output.push(ch);
            continue;
        }
        output.push(match chars.next()? {
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            '\\' => '\\',
            '"' => '"',
            '\'' => '\'',
            'x' => {
                let a = chars.next()?.to_digit(16)?;
                let b = chars.next()?.to_digit(16)?;
                char::from_u32(a * 16 + b)?
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let mut value = 0_u32;
                let mut ended = false;
                let mut digits = 0;
                for _ in 0..7 {
                    let next = chars.next()?;
                    if next == '}' {
                        ended = true;
                        break;
                    }
                    value = value.checked_mul(16)?.checked_add(next.to_digit(16)?)?;
                    digits += 1;
                }
                if !ended || digits == 0 {
                    return None;
                }
                char::from_u32(value)?
            }
            _ => return None,
        });
    }
    Some(output)
}

fn integer_limit(input: &str) -> Option<usize> {
    let negative = input.starts_with('-');
    let input = input.strip_prefix(['+', '-']).unwrap_or(input);
    let (radix, digits) = match input.get(..2) {
        Some("0x" | "0X") => (16, input.get(2..)?),
        Some("0o" | "0O") => (8, input.get(2..)?),
        Some("0b" | "0B") => (2, input.get(2..)?),
        _ => (10, input),
    };
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') {
        return None;
    }
    let mut value = 0_usize;
    for digit in digits.chars().filter(|c| *c != '_') {
        value = value
            .checked_mul(usize::try_from(radix).ok()?)?
            .checked_add(usize::try_from(digit.to_digit(radix)?).ok()?)?;
    }
    if negative && value != 0 {
        None
    } else {
        Some(value)
    }
}
