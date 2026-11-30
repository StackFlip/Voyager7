//! Native Vista/Win7 frame extension. Under the Aero custom frame (`aero7`) the
//! glass also covers the caption band above the strip; nothing else of the
//! nonclient frame is replaced here.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use core::{cell::Cell, ptr};
use windows_sys::{
    Win32::{
        Foundation::HWND,
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, GetSysColor, HBITMAP, HDC,
            HGDIOBJ, ReleaseDC, SRCCOPY, ScreenToClient, SelectObject,
        },
        UI::WindowsAndMessaging::{GetPropW, RemovePropW, SetPropW},
    },
    w,
};

pub fn mode(window: HWND) -> usize {
    // SAFETY: Scalar property, never a retained Rust reference.
    unsafe { GetPropW(window, w!("V7GlassMode")) as usize }
}
pub fn refresh(window: HWND, height: u32) {
    if !crate::caption::legacy() {
        return;
    }
    // SAFETY: Dynamically resolved documented Vista APIs; libraries stay loaded through calls.
    unsafe {
        use windows_sys::Win32::{
            Foundation::FreeLibrary,
            System::LibraryLoader::{GetProcAddress, LoadLibraryW},
        };
        let dwm = LoadLibraryW(w!("dwmapi.dll"));
        let theme = LoadLibraryW(w!("uxtheme.dll"));
        let mut composition = 0_i32;
        if !dwm.is_null()
            && let Some(address) = GetProcAddress(dwm, c"DwmIsCompositionEnabled".as_ptr().cast())
        {
            let query: unsafe extern "system" fn(*mut i32) -> i32 = core::mem::transmute(address);
            if query(&raw mut composition) < 0 {
                composition = 0;
            }
        }
        let mut themed = false;
        if !theme.is_null()
            && let Some(address) = GetProcAddress(theme, c"IsThemeActive".as_ptr().cast())
        {
            let query: unsafe extern "system" fn() -> i32 = core::mem::transmute(address);
            themed = query() != 0;
        }
        let mut extended = false;
        // The Aero custom frame's caption band is client area above the strip.
        let top = crate::aero7::band(window) + height;
        if !dwm.is_null()
            && let Some(address) =
                GetProcAddress(dwm, c"DwmExtendFrameIntoClientArea".as_ptr().cast())
        {
            let extend: unsafe extern "system" fn(HWND, *const i32) -> i32 =
                core::mem::transmute(address);
            let margins = if composition != 0 && crate::backdrop::active(window) {
                crate::backdrop::MARGINS
            } else {
                [0, 0, if composition != 0 { top as i32 } else { 0 }, 0]
            };
            extended = extend(window, margins.as_ptr()) >= 0 && composition != 0;
        }
        SetPropW(
            window,
            w!("V7GlassMode"),
            (if extended {
                1
            } else if themed {
                2
            } else {
                3
            }) as usize as _,
        );
        SetPropW(
            window,
            w!("V7GlassMargin"),
            (if extended { top } else { 0 }) as usize as _,
        );
        if !dwm.is_null() {
            FreeLibrary(dwm);
        }
        if !theme.is_null() {
            FreeLibrary(theme);
        }
    }
}
/// Windows 7 strip chrome selected by the current composition/theme state.
pub fn chrome(window: HWND) -> v7_tab_strip::Chrome {
    // High contrast uses the Classic chrome: system colours only, no gloss.
    if mode(window) != 0 && crate::caption::high_contrast() {
        return v7_tab_strip::Chrome::Classic;
    }
    match mode(window) {
        1 => v7_tab_strip::Chrome::Aero,
        2 => v7_tab_strip::Chrome::Basic,
        3 => v7_tab_strip::Chrome::Classic,
        _ => v7_tab_strip::Chrome::Flat,
    }
}
/// Live system colours for the Basic/Classic rows and the Classic app button.
pub fn palette(focused: bool) -> v7_tab_strip::Palette {
    let rgb = |id| {
        // SAFETY: Read-only system colour query.
        let color = unsafe { GetSysColor(id) };
        [color as u8, (color >> 8) as u8, (color >> 16) as u8]
    };
    v7_tab_strip::Palette {
        face: rgb(15),
        highlight: rgb(20),
        light: rgb(22),
        shadow: rgb(16),
        dark: rgb(21),
        text: rgb(18),
        window: rgb(5),
        caption: rgb(if focused { 2 } else { 3 }),
        caption_text: rgb(if focused { 9 } else { 19 }),
        gradient: rgb(if focused { 27 } else { 28 }),
    }
}
/// Width of the application-button slot (54 px at 96 DPI): the ☰'s input.
pub fn app_slot() -> i32 {
    (i32::from(crate::dpi::current()) * 9 + 8) / 16
}
/// Everything left of the tabs: the application button, and when the strip
/// holds the administrator shield (`strip_shield`) the shield's cell after it
/// (21 px at 96 DPI), which drags the window like the empty strip.
pub fn slot(window: HWND, chrome: v7_tab_strip::Chrome) -> i32 {
    app_slot()
        + if strip_shield(window, chrome) && crate::elevation::shield() {
            (i32::from(crate::dpi::current()) * 21 + 48) / 96
        } else {
            0
        }
}
/// Whether the strip shows the administrator shield: only under Aero without
/// the custom frame (Vista or Windows 7 when `aero7` is off). Basic, Classic
/// and the Aero custom frame show it in the caption (title7, aero7,
/// docs/history/w70-2026-11-09.txt, docs/history/w72-2026-11-10.txt).
pub fn strip_shield(window: HWND, chrome: v7_tab_strip::Chrome) -> bool {
    chrome == v7_tab_strip::Chrome::Aero && !crate::aero7::on(window)
}
/// The administrator shield right of the application button (see
/// `strip_shield`): 7 px after it (2 px into the shield's cell), on the
/// button's vertical centre.
#[allow(clippy::cast_precision_loss)]
pub fn shield_rect(height: u32, unit: f32) -> Option<v7_tab_strip::Shield> {
    if !crate::elevation::shield() {
        return None;
    }
    let dpi = crate::dpi::current();
    let (width, tall, stroke) = v7_core::shield::size(v7_core::caption::SHIELD_W7, dpi);
    let app = app_rect(height, unit);
    let left = app.x + app.width + ((7 * i32::from(dpi) + 48) / 96) as f32;
    let top = app.y + libm::floorf((app.height + 1.0 - tall as f32) * 0.5);
    Some(v7_tab_strip::Shield {
        rect: v7_core::tab_strip::Rect::new(left, top, width as f32, tall as f32),
        stroke,
        contrast: crate::caption::high_contrast(),
    })
}
/// Application button inside the slot, standing on the strip's bottom edge.
#[allow(clippy::cast_precision_loss)]
pub fn app_rect(height: u32, unit: f32) -> v7_core::tab_strip::Rect {
    use v7_core::tab_strip::pixels;
    let s = unit / 12.0;
    let top = pixels(unit / 3.0);
    let left = pixels(2.0 * s);
    v7_core::tab_strip::Rect::new(
        left,
        top,
        app_slot() as f32 - left - pixels(5.0 * s),
        height as f32 - pixels(s).max(1.0) - top,
    )
}
/// One persistent top-down DIB per strip size. SRCCOPY preserves premultiplied
/// BGRA in the DWM redirection surface; no swap chain covers the glass margin.
#[derive(Debug)]
pub struct Surface {
    owner: Cell<HWND>,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: i32,
    height: i32,
}
impl Surface {
    pub fn new(width: u32, height: u32) -> Result<Self, u32> {
        // SAFETY: Bounded strip dimensions; selected bitmap remains alive until Drop.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    ..core::mem::zeroed()
                },
                ..core::mem::zeroed()
            };
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                ptr::null_mut(),
                0,
            );
            if dc.is_null() || bitmap.is_null() {
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                return Err(8);
            }
            let previous = SelectObject(dc, bitmap);
            Ok(Self {
                owner: Cell::new(ptr::null_mut()),
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width: width as i32,
                height: height as i32,
            })
        }
    }
    pub fn present(&self, window: HWND, bitmap: &[u8]) -> Result<(), u32> {
        let bytes = self.width as usize * self.height as usize * 4;
        let source = bitmap.get(54..54 + bytes).ok_or(8_u32)?;
        // SAFETY: Source matches the persistent DIB allocation. Copy only the client strip.
        unsafe {
            GdiFlush();
            ptr::copy_nonoverlapping(source.as_ptr(), self.bits, bytes);
            // Publish only the initialized DIB. WM_PAINT may arrive synchronously
            // inside a native move loop, before the queued widget event runs.
            self.owner.set(window);
            SetPropW(window, w!("V7StripDC"), self.dc);
            SetPropW(window, w!("V7StripWidth"), self.width as usize as _);
            SetPropW(window, w!("V7StripHeight"), self.height as usize as _);
            let dc = GetDC(window);
            let top = crate::aero7::band(window) as i32;
            let success = BitBlt(dc, 0, top, self.width, self.height, self.dc, 0, 0, SRCCOPY);
            ReleaseDC(window, dc);
            if success == 0 {
                return Err(8);
            }
        }
        Ok(())
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: Restore selection before freeing our owned bitmap/DC.
        unsafe {
            let owner = self.owner.get();
            if !owner.is_null() && GetPropW(owner, w!("V7StripDC")) == self.dc {
                RemovePropW(owner, w!("V7StripDC"));
                RemovePropW(owner, w!("V7StripWidth"));
                RemovePropW(owner, w!("V7StripHeight"));
            }
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
/// Copy the retained strip during the paint transaction, using its damage clip.
/// No GPU readback, widget rebuild or atlas upload is needed for exposure.
pub fn repaint(window: HWND, target: HDC) {
    // SAFETY: The owning Surface publishes its initialized DC on this UI thread
    // and removes it before destroying the DC. BeginPaint clips the destination.
    unsafe {
        let source = GetPropW(window, w!("V7StripDC"));
        if !source.is_null() && !GetPropW(window, w!("V7TabHeight")).is_null() {
            let width = GetPropW(window, w!("V7StripWidth")) as usize as i32;
            let height = GetPropW(window, w!("V7StripHeight")) as usize as i32;
            let top = crate::aero7::band(window) as i32;
            BitBlt(target, 0, top, width, height, source, 0, 0, SRCCOPY);
        }
    }
}
pub fn hit(window: HWND, long: isize) -> isize {
    // SAFETY: Convert screen coordinates; scalar properties describe the painted strip.
    unsafe {
        let mut point = windows_sys::Win32::Foundation::POINT {
            x: i32::from(long as i16),
            y: i32::from((long >> 16) as i16),
        };
        ScreenToClient(window, &raw mut point);
        point.y -= crate::aero7::band(window) as i32;
        let height = GetPropW(window, w!("V7TabHeight")) as usize as i32;
        if point.y >= 0
            && point.y < height
            && point.x >= app_slot()
            && !crate::caption::interactive(window, point.x)
        {
            2
        } else {
            1
        }
    }
}
/// Keep the system menu on the frame host even when client input is translated.
pub fn message(window: HWND, message: u32, word: usize, long: isize) -> Option<isize> {
    if word != 2 || !matches!(message, 0x00a4 | 0x00a5) {
        return None;
    }
    if message == 0x00a5 {
        // SAFETY: Native popup on our live HWND; only a scalar command survives.
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetSystemMenu, SendMessageW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                WM_SYSCOMMAND,
            };
            let command = TrackPopupMenu(
                GetSystemMenu(window, 0),
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                i32::from(long as i16),
                i32::from((long >> 16) as i16),
                0,
                window,
                ptr::null(),
            );
            if command != 0 {
                SendMessageW(window, WM_SYSCOMMAND, command as usize, 0);
            }
        }
    }
    Some(0)
}
