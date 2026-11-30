//! Cold diagnostic queries. No observers or additional render-state work.
use crate::{Terminal, check, ffi};
use alloc::{borrow::Cow, string::String};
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
    /// The program's title (OSC 0/2), empty when it set none: the report's
    /// `title` without building the rest of the report. Lossy UTF-8.
    #[must_use]
    pub fn osc_title(&self) -> Cow<'_, str> {
        self.string_value(12)
    }
    /// The program's working directory (OSC 7), empty when it reported none:
    /// the report's `directory` alone. Lossy UTF-8.
    #[must_use]
    pub fn osc_directory(&self) -> Cow<'_, str> {
        self.string_value(13)
    }
    /// A string-valued key; the borrow ends before the terminal can change.
    fn string_value(&self, key: u32) -> Cow<'_, str> {
        let mut s = ffi::StringView::default();
        // SAFETY: Keys 12 and 13 write a view of terminal-owned bytes, which
        // stay unchanged while `self` is borrowed.
        unsafe {
            if self.get(key, &mut s).is_ok() && !s.pointer.is_null() {
                return String::from_utf8_lossy(core::slice::from_raw_parts(s.pointer, s.len));
            }
        }
        Cow::Borrowed("")
    }
    #[must_use]
    pub fn inspector_screen(&self) -> ScreenReport {
        let mut report = ScreenReport::default();
        // SAFETY: Each key below matches its documented terminal.h output type.
        unsafe {
            for (key, target) in [(12, &mut report.title), (13, &mut report.directory)] {
                let mut s = ffi::StringView::default();
                if self.get(key, &mut s).is_ok() && !s.pointer.is_null() {
                    let bytes = core::slice::from_raw_parts(s.pointer, s.len);
                    *target = String::from_utf8_lossy(bytes).into();
                }
            }
            let _ = self.get(15, &mut report.scrollback_rows);
            let mut scroll = [0_u64; 3];
            let _ = self.get(9, &mut scroll);
            report.viewport_offset = scroll[1];
            let _ = self.get(8, &mut report.kitty_flags);
            let _ = self.get(43, &mut report.modify_other_keys_2);
            report.page.size = size_of::<PageInfo>();
            report.page_available = self.get(44, &mut report.page).is_ok();
            let _ = self.get(45, &mut report.screen_max_bytes);
            let mut location = ffi::StringView::default();
            if self.get(46, &mut location).is_ok() && !location.pointer.is_null() {
                report.viewport_location = String::from_utf8_lossy(core::slice::from_raw_parts(
                    location.pointer,
                    location.len,
                ))
                .into();
            }
            let mut limit = 0_usize;
            if self.get(34, &mut limit).is_ok() {
                report.memory_limit = Some(limit);
            }
            report.memory.size = size_of::<MemoryUsage>();
            report.memory_available = self.get(42, &mut report.memory).is_ok();
        }
        report
    }
    /// Mode state for a `v7_core::inspector_view::MODES` entry. ANSI modes use
    /// the high-bit namespace in Ghostty's public mode ABI.
    #[must_use]
    pub fn inspector_mode(&self, code: u16, private: bool) -> bool {
        self.mode(if private { code } else { code | 0x8000 })
    }
    /// Query a viewport cell without disturbing the render iterator.
    /// # Errors
    /// Returns invalid positions or unavailable cell data.
    #[allow(clippy::too_many_lines)] // Bounded cold FFI query with explicit output types.
    pub fn inspector_cell(&self, x: u16, y: u16) -> Result<CellReport, crate::Error> {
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
        let mut report = CellReport {
            width,
            foreground: source(&style.foreground),
            background: source(&style.background),
            underline: style.underline,
            attributes: [
                ("Bold", style.bold),
                ("Italic", style.italic),
                ("Faint", style.faint),
                ("Blinking", style.blink),
                ("Inverse", style.inverse),
                ("Invisible", style.invisible),
                ("Strikethrough", style.strike),
            ],
            ..CellReport::default()
        };
        for cp in graphemes.get(..count).unwrap_or_default() {
            if let Some(c) = char::from_u32(*cp) {
                report.text.push(c);
            }
            if !report.codepoints.is_empty() {
                report.codepoints.push(' ');
            }
            let _ = write!(report.codepoints, "U+{cp:04X}");
        }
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
        report.hyperlink = String::from_utf8_lossy(uri.get(..len).unwrap_or_default()).into();
        Ok(report)
    }
}
fn source(color: &ffi::AlignedColor) -> ColorSource {
    match color.tag {
        1 => ColorSource::Palette(color.value[0]),
        2 => ColorSource::Rgb([color.value[0], color.value[1], color.value[2]]),
        _ => ColorSource::Default,
    }
}
/// Public terminal.h sized memory report.
#[repr(C)]
#[derive(Debug, Default)]
pub struct MemoryUsage {
    pub size: usize,
    pub compression_supported: bool,
    pub primary: [u64; 6],
    pub alternate: [u64; 6],
}
/// Read-only cursor-page metadata from patch 0005's sized C ABI.
#[repr(C)]
#[derive(Debug, Default)]
pub struct PageInfo {
    pub size: usize,
    pub memory_bytes: usize,
    pub vm_pages: usize,
    pub unique_styles: usize,
    pub grapheme_entries: usize,
    pub capacity_columns: usize,
    pub capacity_rows: usize,
    pub capacity_styles: usize,
    pub capacity_grapheme_bytes: usize,
    pub columns: usize,
    pub rows: usize,
}
/// Screen state that is not part of the render snapshot.
#[derive(Debug, Default)]
pub struct ScreenReport {
    pub title: String,
    pub directory: String,
    pub scrollback_rows: usize,
    pub viewport_offset: u64,
    pub kitty_flags: u8,
    pub modify_other_keys_2: bool,
    pub page: PageInfo,
    pub page_available: bool,
    pub screen_max_bytes: usize,
    pub viewport_location: String,
    pub memory: MemoryUsage,
    pub memory_available: bool,
    pub memory_limit: Option<usize>,
}
/// Where a cell's style color comes from, before rendering resolves it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorSource {
    #[default]
    Default,
    Palette(u8),
    Rgb([u8; 3]),
}
/// One viewport cell's content and style attributes.
#[derive(Debug, Default)]
pub struct CellReport {
    pub text: String,
    /// `U+XXXX` per codepoint, space separated.
    pub codepoints: String,
    /// Ghostty's packed width tag; see `v7_core::inspector_view::cell_width`.
    pub width: u32,
    pub foreground: ColorSource,
    pub background: ColorSource,
    /// Ghostty's underline style; see `v7_core::inspector_view::underline`.
    pub underline: i32,
    /// Named on/off style attributes in display order.
    pub attributes: [(&'static str, bool); 7],
    pub hyperlink: String,
}
unsafe extern "C" {
    fn ghostty_grid_ref_hyperlink_uri(
        reference: *const ffi::GridRef,
        out: *mut u8,
        capacity: usize,
        len: *mut usize,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_info_size_contract() -> Result<(), crate::Error> {
        #[repr(C)]
        struct Extended {
            page: PageInfo,
            canary: usize,
        }

        let terminal = Terminal::new(40, 8)?;
        let mut small = PageInfo {
            size: size_of::<PageInfo>() - 1,
            memory_bytes: 123,
            ..PageInfo::default()
        };
        // SAFETY: The output is fully allocated, even though its declared size is short.
        assert!(unsafe { terminal.get(44, &mut small) }.is_err());
        assert_eq!(small.memory_bytes, 123);
        let mut large = Extended {
            page: PageInfo {
                size: size_of::<Extended>(),
                ..PageInfo::default()
            },
            canary: 0x1234,
        };
        // SAFETY: The extended allocation starts with the documented C struct.
        unsafe {
            terminal.get(44, &mut large)?;
        }
        assert_eq!(large.canary, 0x1234);
        assert_eq!(large.page.size, size_of::<Extended>());
        assert_eq!(large.page.columns, 40);
        Ok(())
    }
}
