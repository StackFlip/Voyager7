//! The Settings description pane: Ghostty's Markdown documentation
//! (`v7_core::doc_text`) in a read-only rich edit control (Windows' own,
//! `msftedit.dll`, Windows XP SP1 and later), so code blocks keep their
//! lines in a monospace font, inline code loses its backticks, list items
//! get bullets, and the text can still be selected and copied. The words are
//! Ghostty's (or Voyager7's own key texts) as written.
// Native HWND dimensions, pixel geometry and packed colours use Win32
// scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
use crate::look::{self, Look};
use alloc::{format, string::String, vec::Vec};
use core::{fmt::Write, ptr};
use v7_core::doc_text::{Block, Span, blocks};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, RECT},
    Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_WINDOW, COLOR_WINDOWTEXT, DT_CALCRECT, DT_NOPREFIX, DT_WORDBREAK,
        DrawTextW, GetDC, GetDeviceCaps, GetObjectW, HFONT, LOGFONTW, LOGPIXELSY, ReleaseDC,
        SelectObject,
    },
    UI::WindowsAndMessaging::{CreateWindowExW, SendMessageW, WM_SETFONT, WS_CHILD, WS_VISIBLE},
};

/// Create the pane: a rich edit when `msftedit.dll` loads, else a plain
/// multi-line edit showing the same text.
pub(crate) fn create(parent: HWND, look: &Look, style: u32, id: i32) -> HWND {
    // SAFETY: msftedit.dll stays loaded for the process; the class name and
    // the parent are live for the synchronous creation.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
        let rich = !LoadLibraryW(windows_sys::core::w!("msftedit.dll")).is_null();
        let class = if rich {
            windows_sys::core::w!("RICHEDIT50W")
        } else {
            windows_sys::core::w!("EDIT")
        };
        let control = CreateWindowExW(
            0,
            class,
            ptr::null(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            1,
            1,
            parent,
            id as _,
            ptr::null_mut(),
            ptr::null(),
        );
        SendMessageW(control, WM_SETFONT, look.body as usize, 0);
        control
    }
}
fn is_rich(control: HWND) -> bool {
    let mut name = [0_u16; 16];
    // SAFETY: The class name is copied into a live local buffer.
    let length = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(control, name.as_mut_ptr(), 16)
    };
    name.get(..usize::try_from(length).unwrap_or(0))
        .is_some_and(|n| n.first() == Some(&u16::from(b'R')))
}

/// Show `text` (documentation Markdown) in the pane.
#[allow(clippy::too_many_lines)] // The plain fallback, then one RTF pass.
pub(crate) fn set(control: HWND, look: &Look, text: &str) {
    if !is_rich(control) {
        let plain: Vec<String> = blocks(text)
            .iter()
            .map(|block| match block {
                Block::Text { spans, bullet, .. } => {
                    let line: String = spans.iter().map(|s| s.text.as_str()).collect();
                    if *bullet {
                        format!("\u{2022} {line}")
                    } else {
                        line
                    }
                }
                Block::Code { text, .. } => text.replace('\n', "\r\n"),
            })
            .collect();
        let units: Vec<u16> = plain
            .join("\r\n\r\n")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: The live edit copies the terminated text synchronously.
        unsafe {
            SendMessageW(control, 0x000c, 0, units.as_ptr() as isize);
        }
        return;
    }
    let dark = crate::theme::dark();
    let p = crate::theme::palette();
    let (ink, back) = if dark {
        (p.text, p.window)
    } else {
        (look::system(COLOR_WINDOWTEXT), look::system(COLOR_WINDOW))
    };
    let shade = if dark {
        p.input
    } else {
        look::blend(look::system(COLOR_BTNFACE), back, 55)
    };
    let mut rtf = header(look, [ink, shade]);
    let dpi = screen_dpi();
    let twips = |px: i32| px * 1440 / dpi.max(1);
    let step = twips(look.x(10));
    let blocks = blocks(text);
    let count = blocks.len();
    for (index, block) in blocks.into_iter().enumerate() {
        // Space between blocks, none after the last, so text that fits
        // needs no scroll bar.
        let gap = if index + 1 == count {
            0
        } else {
            twips(look.unit.1 / 2)
        };
        match block {
            Block::Text {
                depth,
                bullet,
                spans,
            } => {
                let indent = step * i32::from(depth);
                if bullet {
                    let hang = twips(look.x(8));
                    let _ = write!(
                        rtf,
                        r"\pard\sa{gap}\li{indent}\fi-{hang}\tx{indent} \bullet\tab "
                    );
                } else {
                    let _ = write!(rtf, "\\pard\\sa{gap}\\li{indent} ");
                }
                for span in &spans {
                    run(&mut rtf, span);
                }
                rtf.push_str("\\par\n");
            }
            Block::Code { depth, text } => {
                let indent = step * i32::from(depth) + twips(look.x(4));
                let _ = write!(rtf, "\\pard\\sa{gap}\\li{indent} {{\\f1\\highlight2 ");
                for (index, line) in text.lines().enumerate() {
                    if index > 0 {
                        rtf.push_str("\\line ");
                    }
                    escape(&mut rtf, &format!(" {line} "));
                }
                rtf.push_str("}\\par\n");
            }
        }
    }
    rtf.push('}');
    rtf.push('\0');
    // SAFETY: Messages to the live rich edit; the RTF outlives the call.
    unsafe {
        // EM_SETBKGNDCOLOR: Windows' window colour in light (wParam 1).
        SendMessageW(control, 0x0443, usize::from(!dark), back as isize);
        // EM_SETTEXTEX, ST_DEFAULT, CP_ACP: RTF is ASCII.
        let options: [u32; 2] = [0, 0];
        SendMessageW(
            control,
            0x0461,
            options.as_ptr() as usize,
            rtf.as_ptr() as isize,
        );
        // Start at the top with nothing selected.
        SendMessageW(control, 0x00b1, 0, 0); // EM_SETSEL
        SendMessageW(control, 0x00b7, 0, 0); // EM_SCROLLCARET
    }
}
fn screen_dpi() -> i32 {
    // SAFETY: The screen DC is borrowed and released here.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
        ReleaseDC(ptr::null_mut(), dc);
        dpi
    }
}
fn face(font: HFONT) -> (String, i32) {
    // SAFETY: LOGFONTW is plain data; GetObjectW fills at most its size.
    let mut logfont: LOGFONTW = unsafe { core::mem::zeroed() };
    // SAFETY: The font handle is live; the output is a local of that size.
    unsafe {
        GetObjectW(
            font,
            core::mem::size_of::<LOGFONTW>() as i32,
            (&raw mut logfont).cast(),
        );
    }
    let length = logfont
        .lfFaceName
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(32);
    let name = String::from_utf16_lossy(logfont.lfFaceName.get(..length).unwrap_or_default());
    (name, logfont.lfHeight.abs())
}
/// The RTF prologue: the body and monospace fonts, text and code colours.
fn header(look: &Look, [ink, shade]: [COLORREF; 2]) -> String {
    let (body, height) = face(look.body);
    let (mono, _) = face(look.mono);
    let dpi = screen_dpi().max(1);
    // Half points.
    let size = (height * 144 + dpi / 2) / dpi;
    let color = |c: COLORREF| {
        format!(
            "\\red{}\\green{}\\blue{};",
            c & 0xff,
            (c >> 8) & 0xff,
            (c >> 16) & 0xff
        )
    };
    let mut rtf = String::from("{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fnil ");
    escape(&mut rtf, &body);
    rtf.push_str(";}{\\f1\\fmodern ");
    escape(&mut rtf, &mono);
    rtf.push_str(";}}{\\colortbl ;");
    rtf.push_str(&color(ink));
    rtf.push_str(&color(shade));
    let _ = writeln!(rtf, "}}\\cf1\\fs{size}");
    rtf
}
fn run(rtf: &mut String, span: &Span) {
    let style = span.style;
    rtf.push('{');
    if style.code {
        rtf.push_str("\\f1\\highlight2 ");
    }
    if style.emphasis {
        rtf.push_str("\\i ");
    }
    if style.strong {
        rtf.push_str("\\b ");
    }
    escape(rtf, &span.text);
    rtf.push('}');
}
/// RTF text: control characters escaped, anything past ASCII as `\uN?`.
fn escape(rtf: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '\\' | '{' | '}' => {
                rtf.push('\\');
                rtf.push(c);
            }
            '\t' => rtf.push_str("\\tab "),
            ' '..='~' => rtf.push(c),
            _ => {
                let mut units = [0_u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(rtf, "\\u{}?", *unit as i16);
                }
            }
        }
    }
}

/// The height the pane needs for `text` at `width` pixels, for layout.
pub(crate) fn height(look: &Look, text: &str, width: i32) -> i32 {
    let gap = look.unit.1 / 2;
    let step = look.x(10);
    let mut total = 0;
    // SAFETY: The screen DC is borrowed, restored and released here.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, look.body);
        for block in blocks(text) {
            let (depth, body, font) = match &block {
                Block::Text { depth, spans, .. } => (
                    *depth,
                    spans.iter().map(|s| s.text.as_str()).collect::<String>(),
                    look.body,
                ),
                Block::Code { depth, text } => (*depth, text.clone(), look.mono),
            };
            let indent = step * i32::from(depth) + look.x(8);
            let units: Vec<u16> = body.encode_utf16().collect();
            let mut rect = RECT {
                right: (width - indent).max(1),
                ..RECT::default()
            };
            SelectObject(dc, font);
            DrawTextW(
                dc,
                units.as_ptr(),
                units.len() as i32,
                &raw mut rect,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
            total += rect.bottom.max(look.unit.1) + gap;
        }
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
    }
    total - gap
}
