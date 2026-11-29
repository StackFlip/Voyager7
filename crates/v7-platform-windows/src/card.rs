//! Rounded Command Palette corners. Windows 7 to 10: a layered frame window
//! behind the palette draws the anti-aliased card (`v7_core::card`); the palette
//! itself stays a normal window with its native EDIT and LISTBOX. Windows 11:
//! DWM rounds the palette itself. Classic and High Contrast stay square.
//!
//! The frame follows the palette's own `WM_WINDOWPOSCHANGING`/`CHANGED`, so
//! every show, hide, move, resize and z-order change of the palette moves it in
//! the same call: it grows before the palette does and shrinks after, so the
//! card always encloses the palette and no intermediate state shows a square
//! edge. It never takes focus, activation or mouse input.
// Bounded physical pixel geometry.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
use alloc::vec::Vec;
use core::ptr;
use v7_core::card::{Card, Rect};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, ClientToScreen,
        CombineRgn, CreateCompatibleDC, CreateDIBSection, CreateRectRgn, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, InvalidateRect, NULLREGION, OffsetRgn, RDW_ALLCHILDREN, RDW_INVALIDATE,
        RDW_UPDATENOW, RGN_DIFF, RedrawWindow, SelectObject,
    },
    UI::WindowsAndMessaging::{
        CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, GCL_STYLE, GW_OWNER,
        GetClassLongPtrW, GetWindow, GetWindowRect, HTTRANSPARENT, IsWindowVisible, MA_NOACTIVATE,
        RegisterClassW, SPI_GETDROPSHADOW, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetClassLongPtrW,
        SetWindowPos, SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow, WINDOWPOS,
        WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_DISABLED, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
    },
};

/// The layered card behind one palette.
#[derive(Debug)]
pub struct Frame {
    window: HWND,
    card: Card,
    surface: [u8; 3],
    border: [u8; 3],
    /// The palette rectangle the frame was last drawn for.
    last: Rect,
    /// `UpdateLayeredWindow` failed: the palette draws its own square border.
    failed: bool,
}
impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: The frame window is ours, on this thread; destroyed exactly once.
        unsafe {
            DestroyWindow(self.window);
        }
    }
}

fn channels(color: COLORREF) -> [u8; 3] {
    [color as u8, (color >> 8) as u8, (color >> 16) as u8]
}

/// Windows 11 (build 22000) rounds popups itself.
fn dwm_rounds() -> bool {
    crate::caption::build() >= 22000
}

impl Frame {
    /// A hidden frame owned by `owner`, or `None` where the palette stays square
    /// or DWM rounds it, or when the window cannot be created.
    pub fn create(owner: HWND, system: bool, surface: COLORREF, border: COLORREF) -> Option<Self> {
        if system || dwm_rounds() {
            return None;
        }
        let mut shadow = 0_i32;
        // SAFETY: Registration and creation on the UI thread; documented ABI.
        unsafe {
            SystemParametersInfoW(SPI_GETDROPSHADOW, 0, (&raw mut shadow).cast(), 0);
            let class = windows_sys::w!("Voyager7PaletteFrame");
            let definition = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: class,
                ..core::mem::zeroed()
            };
            // A second registration fails harmlessly with the class already present.
            RegisterClassW(&raw const definition);
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class,
                ptr::null(),
                WS_POPUP | WS_DISABLED,
                0,
                0,
                0,
                0,
                owner,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            (!window.is_null()).then(|| Self {
                window,
                card: Card::new(f32::from(crate::dpi::current()) / 96.0, shadow != 0),
                surface: channels(surface),
                border: channels(border),
                last: Rect::default(),
                failed: false,
            })
        }
    }
    /// The palette draws its own square border instead.
    pub fn failed(&self) -> bool {
        self.failed
    }
    /// The palette's `WM_WINDOWPOSCHANGING`: hide first, grow or show first.
    pub fn changing(&mut self, palette: HWND, position: &WINDOWPOS) {
        // SAFETY: Both windows are live on this thread.
        unsafe {
            if position.flags & SWP_HIDEWINDOW != 0 {
                self.place(SWP_HIDEWINDOW);
                return;
            }
            let showing = position.flags & SWP_SHOWWINDOW != 0;
            if self.failed || (!showing && IsWindowVisible(palette) == 0) {
                return;
            }
            let mut rect = screen(palette);
            if position.flags & SWP_NOMOVE == 0 {
                rect = Rect {
                    left: position.x,
                    top: position.y,
                    right: position.x + rect.width(),
                    bottom: position.y + rect.height(),
                };
            }
            if position.flags & SWP_NOSIZE == 0 {
                rect.right = rect.left + position.cx;
                rect.bottom = rect.top + position.cy;
            }
            // Shrinking waits for WM_WINDOWPOSCHANGED, so the card still covers.
            let shrinks = rect.left == self.last.left
                && rect.top == self.last.top
                && rect.width() <= self.last.width()
                && rect.height() <= self.last.height();
            if !shrinks || showing {
                self.sync(palette, rect);
            }
            if showing && !self.failed {
                self.place(SWP_SHOWWINDOW);
            }
        }
    }
    /// The palette's `WM_WINDOWPOSCHANGED`: shrink, and stay directly below it.
    pub fn changed(&mut self, palette: HWND, position: &WINDOWPOS) {
        // SAFETY: Both windows are live on this thread.
        unsafe {
            if self.failed || IsWindowVisible(palette) == 0 {
                return;
            }
            self.sync(palette, screen(palette));
            if position.flags & SWP_NOZORDER == 0 || position.flags & SWP_SHOWWINDOW != 0 {
                SetWindowPos(
                    self.window,
                    palette,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
    }
    fn place(&self, show: u32) {
        // SAFETY: The frame window is live on this thread.
        unsafe {
            SetWindowPos(
                self.window,
                ptr::null_mut(),
                0,
                0,
                0,
                0,
                show | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    /// Redraw the card for a palette at `rect` and move the frame there, in one
    /// `UpdateLayeredWindow`. On failure the frame hides for good and the
    /// palette repaints with its own border.
    fn sync(&mut self, palette: HWND, rect: Rect) {
        if rect == self.last {
            return;
        }
        let before = self.card.frame(self.last);
        let after = self.card.frame(rect);
        let drawn = after.is_some_and(|frame| self.draw(frame));
        if drawn {
            self.last = rect;
            if let (Some(before), Some(after)) = (before, after) {
                self.expose(before, after);
            }
            return;
        }
        self.failed = true;
        self.place(SWP_HIDEWINDOW);
        // SAFETY: The palette is live on this thread.
        unsafe {
            InvalidateRect(palette, ptr::null(), 0);
        }
    }
    /// Repaint what a shrinking card uncovered at once. Without composition
    /// (Windows 7 Basic) that strip otherwise keeps the old palette's pixels
    /// until the terminal's queued repaint; the terminal's synchronous paint
    /// redraws retained buffers only (W59).
    fn expose(&self, before: Rect, after: Rect) {
        // SAFETY: Regions are created and deleted here; the owner is live.
        unsafe {
            if IsWindowVisible(self.window) == 0 {
                return;
            }
            let owner = GetWindow(self.window, GW_OWNER);
            let gone = CreateRectRgn(before.left, before.top, before.right, before.bottom);
            let kept = CreateRectRgn(after.left, after.top, after.right, after.bottom);
            if !owner.is_null()
                && !gone.is_null()
                && !kept.is_null()
                && CombineRgn(gone, gone, kept, RGN_DIFF) > NULLREGION
            {
                let mut origin = POINT::default();
                ClientToScreen(owner, &raw mut origin);
                OffsetRgn(gone, -origin.x, -origin.y);
                RedrawWindow(
                    owner,
                    ptr::null(),
                    gone,
                    RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                );
            }
            DeleteObject(gone);
            DeleteObject(kept);
        }
    }
    /// The card as premultiplied 32-bit pixels, top row first.
    fn pixels(&self, (width, height): (i32, i32)) -> Vec<u32> {
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let [b, g, r, a] =
                    self.card
                        .pixel((x, y), (width, height), self.surface, self.border);
                pixels.push(u32::from_le_bytes([b, g, r, a]));
            }
        }
        pixels
    }
    fn draw(&self, frame: Rect) -> bool {
        let (width, height) = (frame.width(), frame.height());
        let pixels = self.pixels((width, height));
        // SAFETY: The DIB is sized to `pixels`; every GDI object is released here.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() {
                return false;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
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
            let mut drawn = false;
            if !bitmap.is_null() && !bits.is_null() {
                ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
                let previous = SelectObject(dc, bitmap);
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let origin = POINT {
                    x: frame.left,
                    y: frame.top,
                };
                let source = POINT::default();
                let size = SIZE {
                    cx: width,
                    cy: height,
                };
                drawn = UpdateLayeredWindow(
                    self.window,
                    ptr::null_mut(),
                    &raw const origin,
                    &raw const size,
                    dc,
                    &raw const source,
                    0,
                    &raw const blend,
                    ULW_ALPHA,
                ) != 0;
                SelectObject(dc, previous);
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            drawn
        }
    }
}

fn screen(window: HWND) -> Rect {
    let mut rect = RECT::default();
    // SAFETY: Read-only query of a live window.
    unsafe {
        GetWindowRect(window, &raw mut rect);
    }
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

/// Before the palette is first shown: the system drop shadow only where no
/// frame draws one (it is square, and would show beside rounded corners), and
/// DWM's own 8 px rounding and border colour on Windows 11 (not Classic/HC).
pub fn prepare(palette: HWND, framed: bool, system: bool, border: COLORREF) {
    // SAFETY: The palette is live on this thread; the class has one palette at a
    // time (it closes when deactivated), and the shadow is created on show.
    unsafe {
        let style = GetClassLongPtrW(palette, GCL_STYLE);
        let wanted = if framed {
            style & !(CS_DROPSHADOW as usize)
        } else {
            style | CS_DROPSHADOW as usize
        };
        if wanted != style {
            SetClassLongPtrW(palette, GCL_STYLE, wanted as isize);
        }
        if !framed && !system && dwm_rounds() {
            dwm_round(palette, border);
        }
    }
}

fn dwm_round(window: HWND, border: COLORREF) {
    // SAFETY: Documented dwmapi export, resolved dynamically; the DLL stays loaded
    // during the synchronous calls.
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(windows_sys::w!("dwmapi.dll"));
        if dll.is_null() {
            return;
        }
        if let Some(address) = GetProcAddress(dll, c"DwmSetWindowAttribute".as_ptr().cast()) {
            let set: unsafe extern "system" fn(HWND, u32, *const u32, u32) -> i32 =
                core::mem::transmute(address);
            // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND; DWMWA_BORDER_COLOR.
            let round = 2_u32;
            set(window, 33, &raw const round, 4);
            set(window, 34, &raw const border, 4);
        }
        FreeLibrary(dll);
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    match message {
        // Clicks on the rim and shadow fall through to the window below.
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // SAFETY: Default processing for our own window.
        _ => unsafe { DefWindowProcW(window, message, word, long) },
    }
}
