//! Bounded, incremental diagnostic histories, created only on explicit opt-in.
extern crate alloc;
use alloc::{
    collections::VecDeque,
    format,
    string::{String, ToString},
    vec::Vec,
};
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
    pub fn receive(&mut self, bytes: &[u8], millis: u64) {
        if self.paused {
            return;
        }
        let mut printable = 0;
        for &b in bytes {
            if self.pending.is_empty() && b >= 32 && b != 127 {
                printable += 1;
                continue;
            }
            if printable != 0 {
                self.record(format!("{millis} ms RX printable run ({printable} bytes)"));
                printable = 0;
            }
            if self.pending.is_empty() && b != 27 {
                self.record(format!("{millis} ms RX C0 {b:02X}"));
                continue;
            }
            self.pending.push(b);
            if self.pending.len() == 2 {
                self.string = matches!(b, b']' | b'P' | b'_' | b'^' | b'X');
            }
            let n = self.pending.len();
            let complete = if self.string {
                b == 7 || self.pending.ends_with(b"\x1b\\") || matches!(b, 24 | 26)
            } else if self.pending.get(1) == Some(&b'[') {
                n > 2 && (0x40..=0x7e).contains(&b)
            } else {
                n >= 2
            };
            if complete || n >= 1024 {
                let label = decode(&self.pending);
                self.record(format!("{millis} ms RX {label}"));
                self.pending.clear();
                self.string = false;
            }
        }
        if printable != 0 {
            self.record(format!("{millis} ms RX printable run ({printable} bytes)"));
        }
    }
}
#[must_use]
pub fn decode(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    if let Some(csi) = s.strip_prefix("\x1b[") {
        if let Some(p) = csi.strip_suffix('m') {
            return format!("SGR {p}");
        }
        if let Some(p) = csi.strip_prefix('?') {
            if let Some(p) = p.strip_suffix('h') {
                return format!("DECSET {p}");
            }
            if let Some(p) = p.strip_suffix('l') {
                return format!("DECRST {p}");
            }
        }
        return format!(
            "CSI {}",
            csi.chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if let Some(osc) = s.strip_prefix("\x1b]") {
        return format!(
            "OSC {}",
            osc.trim_end_matches('\x07')
                .trim_end_matches("\x1b\\")
                .escape_debug()
        );
    }
    format!("{}", s.escape_debug())
}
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
        let _ = write!(hex, "{b:02X} ");
    }
    format!(
        "{:?} physical={} scan={:02X} VK={:02X} mods={:?} text={:?} binding={} encoding={} TX [{}]",
        key.action,
        event.key.code(),
        key.scan_code,
        key.virtual_key,
        key.modifiers,
        event.text,
        matched,
        encoding,
        hex
    )
}
