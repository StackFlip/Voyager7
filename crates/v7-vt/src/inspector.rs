//! Cold diagnostic queries. No observers or additional render-state work.
use crate::{Terminal, check, ffi};
use alloc::{format, string::String};
use core::{fmt::Write, mem::size_of, ptr};
impl Terminal {
    #[must_use]
    pub fn inspector_kitty_flags(&self) -> u8 {
        let mut flags = 0_u8; // SAFETY: Key 8 writes one byte.
        unsafe {
            let _ = self.get(8, &mut flags);
        }
        flags
    }
    #[must_use]
    pub fn inspector_screen(&self) -> String {
        let mut result = String::new();
        // SAFETY: Each key below matches its documented terminal.h output type.
        unsafe {
            for (key, label) in [(12, "Title"), (13, "Working directory")] {
                let mut s = ffi::StringView::default();
                if self.get(key, &mut s).is_ok() && !s.pointer.is_null() {
                    let bytes = core::slice::from_raw_parts(s.pointer, s.len);
                    let _ = writeln!(result, "{label}: {}", String::from_utf8_lossy(bytes));
                }
            }
            let mut rows = 0_usize;
            let _ = self.get(15, &mut rows);
            let mut scroll = [0_u64; 3];
            let _ = self.get(9, &mut scroll);
            let mut kitty = 0_u8;
            let _ = self.get(8, &mut kitty);
            let _ = writeln!(
                result,
                "Scrollback rows: {rows}\nViewport offset: {}\nKitty keyboard flags: {kitty}",
                scroll[1]
            );
        }
        for (mode, label) in [
            (1, "DECCKM"),
            (66, "DECKPAM"),
            (7, "Autowrap"),
            (6, "Origin"),
            (2004, "Bracketed paste"),
            (1004, "Focus events"),
            (9, "Mouse X10"),
            (1000, "Mouse normal"),
            (1002, "Mouse button"),
            (1003, "Mouse any-event"),
            (1005, "Mouse UTF8"),
            (1006, "Mouse SGR"),
            (1015, "Mouse URXVT"),
            (1016, "Mouse pixel"),
            (2026, "Synchronized output / hold"),
            (9001, "Win32 input"),
            (1049, "Alt-screen 1049"),
            (47, "Alt-screen 47"),
            (5, "Reverse video"),
        ] {
            let _ = writeln!(
                result,
                "{label} ({mode}): {}",
                if self.mode(mode) { "on" } else { "off" }
            );
        }
        // ANSI modes use the high-bit namespace in Ghostty's public mode ABI.
        let _ = writeln!(
            result,
            "Insert (4): {}",
            if self.mode(0x8004) { "on" } else { "off" }
        );
        result
    }
    /// Query a viewport cell without disturbing the render iterator.
    /// # Errors
    /// Returns invalid positions or unavailable cell data.
    #[allow(clippy::too_many_lines)] // Bounded cold FFI query with explicit output types.
    pub fn inspector_cell(&self, x: u16, y: u16) -> Result<String, crate::Error> {
        let mut reference = ffi::GridRef {
            size: size_of::<ffi::GridRef>(),
            ..ffi::GridRef::default()
        };
        let mut style = ffi::Style {
            size: size_of::<ffi::Style>(),
            ..ffi::Style::default()
        };
        let mut cell = 0_u64;
        let mut width = 0_u32;
        let mut graphemes = [0_u32; 256];
        let mut count = 0;
        // SAFETY: Viewport coordinate tag and outputs match the pinned public headers.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                ffi::Point {
                    tag: 1,
                    value: ffi::Coordinate {
                        coordinate: ffi::Position { x, y: u32::from(y) },
                    },
                },
                &raw mut reference,
            ))?;
            check(ffi::ghostty_grid_ref_style(
                &raw const reference,
                &raw mut style,
            ))?;
            check(ffi::ghostty_grid_ref_cell(
                &raw const reference,
                &raw mut cell,
            ))?;
            check(ffi::ghostty_cell_get(
                cell,
                3,
                ptr::from_mut(&mut width).cast(),
            ))?;
            check(ffi::ghostty_grid_ref_graphemes(
                &raw const reference,
                graphemes.as_mut_ptr(),
                graphemes.len(),
                &raw mut count,
            ))?;
        }
        let mut text = String::new();
        let mut cps = String::new();
        for cp in graphemes.get(..count).unwrap_or_default() {
            if let Some(c) = char::from_u32(*cp) {
                text.push(c);
            }
            let _ = write!(cps, "U+{cp:04X} ");
        }
        let color = |c: &ffi::AlignedColor| match c.tag {
            1 => format!("palette index {}", c.value[0]),
            2 => format!(
                "RGB #{:02X}{:02X}{:02X}",
                c.value[0], c.value[1], c.value[2]
            ),
            _ => String::from("default"),
        };
        let mut uri = [0_u8; 2048];
        let mut len = 0;
        // SAFETY: Reference is live during this nonmutating query, buffer is bounded.
        unsafe {
            let _ = ghostty_grid_ref_hyperlink_uri(
                &raw const reference,
                uri.as_mut_ptr(),
                uri.len(),
                &raw mut len,
            );
        }
        Ok(format!(
            "Row: {y} Column: {x} (zero based)\nGrapheme: {text:?}\nCodepoints: {cps}\nCell width: {} columns (packed width {width})\nForeground source: {}\nBackground source: {}\nBold: {} Italic: {} Underline style: {}\nStrike: {} Inverse: {} Faint: {} Blink: {} Invisible: {}\nHyperlink: {}",
            match width {
                0 => 1,
                1 => 2,
                _ => 0,
            },
            color(&style.foreground),
            color(&style.background),
            style.bold,
            style.italic,
            style.underline,
            style.strike,
            style.inverse,
            style.faint,
            style.blink,
            style.invisible,
            String::from_utf8_lossy(uri.get(..len).unwrap_or_default())
        ))
    }
}
unsafe extern "C" {
    fn ghostty_grid_ref_hyperlink_uri(
        reference: *const ffi::GridRef,
        out: *mut u8,
        capacity: usize,
        len: *mut usize,
    ) -> i32;
}
