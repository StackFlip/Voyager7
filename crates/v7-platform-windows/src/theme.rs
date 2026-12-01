//! The app UI theme, Ghostty's `window-theme` (`v7_core::window_theme`):
//! light or dark for Settings, the Inspector, About, the command palette,
//! menus, prompts, notices and the title bars of Voyager7's own windows.
//!
//! Light is Windows' own look: system colours and native control drawing,
//! as before. Dark is one palette (Windows Terminal's dark settings colours)
//! painted the same way on every Windows version, because Windows 7 has no
//! dark control theme at all: push buttons, check boxes and column headers
//! are custom-drawn (`NM_CUSTOMDRAW`), drop-down lists and spin buttons paint
//! their own face (`subclass`), text fields and lists take their colours
//! from `WM_CTLCOLOR*` and a one-pixel frame their parent paints (`frames`),
//! and scroll bars are Voyager7's own (`crate::scroll`). Windows 10 1809 and
//! later also get dark title bars (`DWMWA_USE_IMMERSIVE_DARK_MODE`) and dark
//! native menus (`SetPreferredAppMode`); Windows 7 keeps its native caption.
//! High Contrast always wins: system colours, native drawing.
// Native HWND dimensions, pixel geometry, packed colours and custom-draw
// results use Win32 scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]
use crate::look::{self, wide};
use core::{
    ptr,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
};
use v7_core::window_theme::WindowTheme;
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT},
    Graphics::Gdi::{
        BeginPaint, COLOR_3DLIGHT, COLOR_BTNSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
        COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateSolidBrush, DT_CENTER, DT_HIDEPREFIX,
        DT_SINGLELINE, DT_VCENTER, EndPaint, HBRUSH, HDC, InvalidateRect, PAINTSTRUCT,
        RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, SetBkColor, SetBkMode,
        SetTextColor, TRANSPARENT,
    },
    UI::{
        Controls::{
            CDDS_ITEMPREPAINT, CDDS_POSTPAINT, CDDS_PREPAINT, CDIS_DEFAULT, CDIS_DISABLED,
            CDIS_FOCUS, CDIS_HOT, CDIS_SELECTED, CDIS_SHOWKEYBOARDCUES, CDRF_DODEFAULT,
            CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_SKIPDEFAULT, NM_CUSTOMDRAW,
            NMCUSTOMDRAW, NMHDR,
        },
        WindowsAndMessaging::{
            CallWindowProcW, EnumThreadWindows, GWL_STYLE, GWLP_WNDPROC, GetClassNameW,
            GetClientRect, GetPropW, GetWindowLongPtrW, GetWindowTextW, RegisterWindowMessageW,
            SetPropW, SetWindowLongPtrW, WM_ERASEBKGND, WM_PAINT, WM_PRINTCLIENT,
        },
    },
};

static SETTING: AtomicU8 = AtomicU8::new(0);
/// The configured terminal background, 0x00RRGGBB (Ghostty's #282c34).
static BACKGROUND: AtomicU32 = AtomicU32::new(0x0028_2c34);
static DARK: AtomicBool = AtomicBool::new(true);
static CONTRAST: AtomicBool = AtomicBool::new(false);
static APPLIED: AtomicBool = AtomicBool::new(false);

/// Take a new `window-theme` and terminal background (start-up and every
/// reload); restyle every open window when the result changes.
pub fn configure(theme: WindowTheme, background: [u8; 3]) {
    let index = WindowTheme::ALL
        .iter()
        .position(|t| *t == theme)
        .unwrap_or(0);
    SETTING.store(u8::try_from(index).unwrap_or(0), Ordering::Relaxed);
    let [r, g, b] = background.map(u32::from);
    BACKGROUND.store(r << 16 | g << 8 | b, Ordering::Relaxed);
    if resolve() {
        refresh_all();
    }
}
/// `WM_SETTINGCHANGE`: Windows' app mode (`ImmersiveColorSet`) or High
/// Contrast changed.
pub(crate) fn setting_changed(word: usize, long: LPARAM) {
    const SPI_SETHIGHCONTRAST: usize = 0x0043;
    let mut immersive = long != 0;
    if immersive {
        let expected = wide("ImmersiveColorSet");
        for (index, unit) in expected.iter().enumerate() {
            // SAFETY: For WM_SETTINGCHANGE a nonzero lParam is a terminated
            // string; reading stops at its first difference, so never past
            // its terminator.
            let actual = unsafe { *(long as *const u16).add(index) };
            if actual != *unit {
                immersive = false;
                break;
            }
        }
    }
    if immersive {
        // Several windows see the same broadcast; count each change once.
        let dark = system_dark();
        if SYSTEM_DARK.swap(u8::from(dark), Ordering::Relaxed) != u8::from(dark) {
            MODE_CHANGES.fetch_add(1, Ordering::Relaxed);
            // The broadcast is sent, not posted: wake the app's loop so it
            // can follow the new mode.
            // SAFETY: A null-window message to this thread's own queue.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                    0,
                    0,
                    0,
                );
            }
        }
    }
    if (immersive || word == SPI_SETHIGHCONTRAST) && resolve() {
        refresh_all();
    }
}
/// Windows' app mode as last seen: 0 light, 1 dark, 2 not read yet.
static SYSTEM_DARK: AtomicU8 = AtomicU8::new(2);
/// How many times Windows' app mode changed while Voyager7 ran.
static MODE_CHANGES: AtomicU32 = AtomicU32::new(0);
/// A counter that moves when Windows' app mode changes (a light/dark
/// `theme` follows it, ADR 0016).
#[must_use]
pub fn mode_changes() -> u32 {
    MODE_CHANGES.load(Ordering::Relaxed)
}
fn setting() -> WindowTheme {
    let index = usize::from(SETTING.load(Ordering::Relaxed));
    WindowTheme::ALL
        .get(index)
        .copied()
        .unwrap_or(WindowTheme::Auto)
}
/// Resolve the theme again; true when the look changed.
fn resolve() -> bool {
    let packed = BACKGROUND.load(Ordering::Relaxed);
    let background = [(packed >> 16) as u8, (packed >> 8) as u8, packed as u8];
    let dark = setting().dark(background, system_dark());
    let contrast = crate::caption::high_contrast();
    let changed = DARK.swap(dark, Ordering::Relaxed) != dark
        || CONTRAST.swap(contrast, Ordering::Relaxed) != contrast;
    let first = !APPLIED.swap(true, Ordering::Relaxed);
    if changed || first {
        app_mode(dark && !contrast);
    }
    changed
}
/// Voyager7's windows are dark now (never under High Contrast).
pub(crate) fn dark() -> bool {
    DARK.load(Ordering::Relaxed) && !CONTRAST.load(Ordering::Relaxed)
}
/// Windows' app mode is dark (Windows 10 1809 and later; light before).
#[must_use]
pub fn system_dark() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    if crate::caption::build() < 17763 {
        return false;
    }
    let mut value = 1_u32;
    let mut size = 4_u32;
    // SAFETY: A DWORD read into a live local of the stated size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::core::w!(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            ),
            windows_sys::core::w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    status == 0 && value == 0
}
/// Native menus and tooltips (the system menu) follow the theme: uxtheme's
/// `SetPreferredAppMode` (ordinal 135, Windows 10 1903+; 1809 has
/// `AllowDarkModeForApp` there, which only follows Windows' mode).
fn app_mode(dark: bool) {
    let build = crate::caption::build();
    if build < 17763 {
        return;
    }
    // SAFETY: uxtheme stays loaded for the process; the ordinals have these
    // signatures on the builds checked above.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(windows_sys::core::w!("uxtheme.dll"));
        if dll.is_null() {
            return;
        }
        let ordinal = |n: usize| GetProcAddress(dll, ptr::without_provenance(n));
        if let Some(mode) = ordinal(135) {
            let mode: unsafe extern "system" fn(i32) -> i32 = core::mem::transmute(mode);
            mode(match (build >= 18362, dark) {
                (true, true) => 2,  // ForceDark
                (true, false) => 3, // ForceLight
                (false, on) => i32::from(on),
            });
        }
        if let Some(refresh) = ordinal(104) {
            let refresh: unsafe extern "system" fn() = core::mem::transmute(refresh);
            refresh();
        }
        if build >= 18362
            && let Some(flush) = ordinal(136)
        {
            let flush: unsafe extern "system" fn() = core::mem::transmute(flush);
            flush();
        }
    }
}
/// A dark or light title bar for one of Voyager7's windows (Windows 10 1809
/// and later; earlier Windows keep their native caption). Call before the
/// window is first shown, and again on a change.
pub(crate) fn frame(window: HWND) {
    if crate::caption::build() < 17763 {
        return;
    }
    // SAFETY: The DLL stays loaded across the synchronous documented call.
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(windows_sys::core::w!("dwmapi.dll"));
        if dll.is_null() {
            return;
        }
        if let Some(address) = GetProcAddress(dll, c"DwmSetWindowAttribute".as_ptr().cast()) {
            let set: unsafe extern "system" fn(HWND, u32, *const i32, u32) -> i32 =
                core::mem::transmute(address);
            let value = i32::from(dark());
            // Attribute 20 since Windows 10 2004; 19 before.
            if set(window, 20, &raw const value, 4) < 0 {
                set(window, 19, &raw const value, 4);
            }
        }
        FreeLibrary(dll);
    }
}
/// The message every open Voyager7 window gets after the theme changed, to
/// rebuild what it derived from the old one.
pub(crate) fn changed_message() -> u32 {
    static MESSAGE: AtomicU32 = AtomicU32::new(0);
    let cached = MESSAGE.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    // SAFETY: Registering a message name has no preconditions.
    let message = unsafe { RegisterWindowMessageW(windows_sys::core::w!("V7ThemeChanged")) };
    MESSAGE.store(message, Ordering::Relaxed);
    message
}
/// Restyle every top-level window of this (the UI) thread.
fn refresh_all() {
    unsafe extern "system" fn each(window: HWND, _: LPARAM) -> i32 {
        frame(window);
        // SAFETY: Synchronous messages and repaints of this thread's windows.
        unsafe {
            // DWM repaints a caption in its new colours only when it is drawn
            // again: draw it inactive and back (or the reverse). The terminal
            // window's own caption is its tab strip.
            if crate::caption::build() >= 17763 && !class_is(window, "Voyager7Window") {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    GetForegroundWindow, IsWindowVisible, SendMessageW, WM_NCACTIVATE,
                };
                if IsWindowVisible(window) != 0 {
                    let active = usize::from(GetForegroundWindow() == window);
                    SendMessageW(window, WM_NCACTIVATE, 1 - active, 0);
                    SendMessageW(window, WM_NCACTIVATE, active, 0);
                }
            }
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                window,
                changed_message(),
                0,
                0,
            );
            RedrawWindow(
                window,
                ptr::null(),
                ptr::null_mut(),
                RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN,
            );
        }
        1
    }
    // SAFETY: Enumerates this thread's windows with a callback that only sends
    // to and repaints them.
    unsafe {
        EnumThreadWindows(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
            Some(each),
            0,
        );
    }
}

/// Colours of the app UI. Light is the system colours; dark is fixed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Palette {
    pub window: COLORREF,
    pub text: COLORREF,
    pub muted: COLORREF,
    /// Command bar and navigation strip.
    pub bar: COLORREF,
    pub rule: COLORREF,
    /// Lists and the category strip.
    pub well: COLORREF,
    /// Text fields.
    pub input: COLORREF,
    pub border: COLORREF,
    pub header: COLORREF,
    pub selection: COLORREF,
    pub selection_idle: COLORREF,
    pub accent: COLORREF,
    pub heading: COLORREF,
    pub button: COLORREF,
    pub button_hot: COLORREF,
    pub button_down: COLORREF,
    pub button_border: COLORREF,
    pub link: COLORREF,
    pub error: COLORREF,
    pub thumb: COLORREF,
    pub thumb_hot: COLORREF,
}
const fn hex(rgb: u32) -> COLORREF {
    (rgb & 0xff) << 16 | (rgb & 0xff00) | (rgb >> 16) & 0xff
}
const DARK_PALETTE: Palette = Palette {
    window: hex(0x20_20_20),
    text: hex(0xe6_e6_e6),
    muted: hex(0x9a_9a_9a),
    bar: hex(0x1b_1b_1b),
    rule: hex(0x33_33_33),
    well: hex(0x1a_1a_1a),
    input: hex(0x2b_2b_2b),
    border: hex(0x4a_4a_4a),
    header: hex(0x26_26_26),
    selection: hex(0x26_42_5f),
    selection_idle: hex(0x33_33_33),
    accent: hex(0x4c_9b_e8),
    heading: hex(0x6c_b4_ff),
    button: hex(0x2d_2d_2d),
    button_hot: hex(0x38_38_38),
    button_down: hex(0x45_45_45),
    button_border: hex(0x55_55_55),
    link: hex(0x6c_b4_ff),
    error: hex(0xff_7b_6e),
    thumb: hex(0x5e_5e_5e),
    thumb_hot: hex(0x8a_8a_8a),
};
pub(crate) fn palette() -> Palette {
    if dark() {
        return DARK_PALETTE;
    }
    let sys = look::system;
    let window = sys(COLOR_WINDOW);
    let contrast = CONTRAST.load(Ordering::Relaxed);
    Palette {
        window,
        text: sys(COLOR_WINDOWTEXT),
        muted: sys(COLOR_GRAYTEXT),
        bar: sys(windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE),
        rule: sys(COLOR_3DLIGHT),
        well: window,
        input: window,
        border: sys(COLOR_BTNSHADOW),
        header: window,
        selection: if contrast {
            sys(COLOR_HIGHLIGHT)
        } else {
            look::blend(sys(COLOR_HIGHLIGHT), window, 22)
        },
        selection_idle: if contrast {
            sys(COLOR_HIGHLIGHT)
        } else {
            look::blend(sys(COLOR_HIGHLIGHT), window, 10)
        },
        accent: sys(COLOR_HIGHLIGHT),
        heading: if contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            look::INSTRUCTION
        },
        button: sys(windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE),
        button_hot: sys(windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE),
        button_down: sys(windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE),
        button_border: sys(COLOR_BTNSHADOW),
        link: sys(COLOR_HOTLIGHT),
        error: if contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            look::ERROR_TEXT
        },
        thumb: if contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            look::rgb([194, 194, 194])
        },
        thumb_hot: if contrast {
            sys(COLOR_HIGHLIGHT)
        } else {
            look::rgb([134, 134, 134])
        },
    }
}
/// A dark system colour for the colour index `index`, or None to keep it.
pub(crate) fn dark_system(index: i32) -> Option<COLORREF> {
    let p = DARK_PALETTE;
    Some(match index {
        5 => p.window,                 // COLOR_WINDOW
        8 | 7 | 9 | 18 | 23 => p.text, // WINDOWTEXT, MENUTEXT, CAPTIONTEXT, BTNTEXT, INFOTEXT
        17 => p.muted,                 // GRAYTEXT
        4 | 15 => p.bar,               // MENU, BTNFACE
        22 => p.rule,                  // 3DLIGHT
        16 | 6 | 21 => p.border,       // BTNSHADOW, WINDOWFRAME, 3DDKSHADOW
        20 => hex(0x3a_3a_3a),         // 3DHILIGHT
        13 => p.accent,                // HIGHLIGHT
        14 => hex(0xff_ff_ff),         // HIGHLIGHTTEXT
        26 => p.link,                  // HOTLIGHT
        24 => p.input,                 // INFOBK
        _ => return None,
    })
}
/// A solid brush of `color` that lives for the process (a bounded cache;
/// past it, the DC brush tinted for this DC).
pub(crate) fn brush(dc: HDC, color: COLORREF) -> HBRUSH {
    const SLOTS: usize = 32;
    static COLORS: [AtomicU32; SLOTS] = [const { AtomicU32::new(u32::MAX) }; SLOTS];
    static HANDLES: [core::sync::atomic::AtomicPtr<core::ffi::c_void>; SLOTS] =
        [const { core::sync::atomic::AtomicPtr::new(ptr::null_mut()) }; SLOTS];
    for (slot, handle) in COLORS.iter().zip(&HANDLES) {
        let value = slot.load(Ordering::Relaxed);
        if value == color {
            return handle.load(Ordering::Relaxed);
        }
        if value == u32::MAX {
            // SAFETY: Creating a GDI brush has no preconditions.
            let created = unsafe { CreateSolidBrush(color) };
            if created.is_null() {
                break;
            }
            handle.store(created, Ordering::Relaxed);
            slot.store(color, Ordering::Relaxed);
            return created;
        }
    }
    // SAFETY: The stock DC brush, tinted on the caller's DC.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::SetDCBrushColor(dc, color);
        windows_sys::Win32::Graphics::Gdi::GetStockObject(
            windows_sys::Win32::Graphics::Gdi::DC_BRUSH,
        )
    }
}
/// `WM_CTLCOLOR*` answer: `text` on `back`, with a matching brush.
pub(crate) fn paint_control(dc: HDC, text: COLORREF, back: COLORREF, transparent: bool) -> LRESULT {
    // SAFETY: The DC comes from the control's colour request.
    unsafe {
        SetTextColor(dc, text);
        SetBkColor(dc, back);
        if transparent {
            SetBkMode(dc, i32::try_from(TRANSPARENT).unwrap_or(1));
        }
    }
    brush(dc, back) as LRESULT
}
/// Colours for an edit or list box (`WM_CTLCOLOREDIT`, `WM_CTLCOLORLISTBOX`).
pub(crate) fn field_color(dc: HDC, list: bool) -> LRESULT {
    let p = palette();
    paint_control(dc, p.text, if list { p.well } else { p.input }, false)
}

fn class_is(window: HWND, name: &str) -> bool {
    let mut buffer = [0_u16; 32];
    // SAFETY: The class name is copied into a live local buffer.
    let length = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), 32) };
    let length = usize::try_from(length).unwrap_or(0);
    let expected = wide(name);
    let Some(actual) = buffer.get(..length) else {
        return false;
    };
    actual.len() + 1 == expected.len()
        && actual.iter().zip(&expected).all(|(a, b)| {
            char::from_u32(u32::from(*a)).map(|c| c.to_ascii_lowercase())
                == char::from_u32(u32::from(*b)).map(|c| c.to_ascii_lowercase())
        })
}
/// `WM_NOTIFY` from a child: in dark mode, draw push buttons, check boxes
/// and column headers ourselves. None leaves the notification to the caller.
pub(crate) fn custom_draw(long: LPARAM) -> Option<LRESULT> {
    if long == 0 || !dark() {
        return None;
    }
    // SAFETY: WM_NOTIFY carries a live NMHDR; NM_CUSTOMDRAW extends it.
    let header = unsafe { &*(long as *const NMHDR) };
    if header.code != NM_CUSTOMDRAW {
        return None;
    }
    // SAFETY: The code identifies an NMCUSTOMDRAW for this call.
    let draw = unsafe { &*(long as *const NMCUSTOMDRAW) };
    if class_is(header.hwndFrom, "Button") {
        return Some(button(draw));
    }
    if class_is(header.hwndFrom, "SysHeader32") {
        return Some(column_header(draw));
    }
    None
}
#[allow(clippy::too_many_lines)] // One custom-draw answer per button kind.
fn button(draw: &NMCUSTOMDRAW) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{BM_GETCHECK, SendMessageW};
    if draw.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let p = palette();
    let window = draw.hdr.hwndFrom;
    // SAFETY: Style and text of the live button that asked to be drawn.
    let (style, label) = unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE) as u32 & 0x0f;
        let mut buffer = [0_u16; 128];
        let count = GetWindowTextW(window, buffer.as_mut_ptr(), 128);
        let label = alloc::string::String::from_utf16_lossy(
            buffer
                .get(..usize::try_from(count).unwrap_or(0))
                .unwrap_or_default(),
        );
        (style, label)
    };
    let state = draw.uItemState;
    let disabled = state & CDIS_DISABLED != 0;
    let cues = state & CDIS_SHOWKEYBOARDCUES != 0;
    let prefix = if cues { 0 } else { DT_HIDEPREFIX };
    let font = font_of(window);
    let rect = draw.rc;
    let ink = if disabled { p.muted } else { p.text };
    match style {
        // BS_CHECKBOX, BS_AUTOCHECKBOX
        2 | 3 => {
            // SAFETY: Check state of the live button.
            let checked = unsafe { SendMessageW(window, BM_GETCHECK, 0, 0) } == 1;
            look::fill(draw.hdc, &rect, p.window);
            let size = crate::app_ui::px(13);
            let top = i32::midpoint(rect.top, rect.bottom) - size / 2;
            let tick = RECT {
                left: rect.left + 1,
                top,
                right: rect.left + 1 + size,
                bottom: top + size,
            };
            check_box(draw.hdc, &tick, checked, state & CDIS_HOT != 0, disabled);
            let text = RECT {
                left: tick.right + crate::app_ui::px(6),
                ..rect
            };
            let format = look::LINE & !windows_sys::Win32::Graphics::Gdi::DT_NOPREFIX | prefix;
            look::text(draw.hdc, font, ink, &text, &label, format);
            if state & CDIS_FOCUS != 0 && cues {
                focus(draw.hdc, &text, &label, font);
            }
        }
        // BS_PUSHBUTTON, BS_DEFPUSHBUTTON
        0 | 1 => {
            let face = if disabled {
                p.button
            } else if state & CDIS_SELECTED != 0 {
                p.button_down
            } else if state & CDIS_HOT != 0 {
                p.button_hot
            } else {
                p.button
            };
            let edge = if !disabled && (state & CDIS_DEFAULT != 0 || state & CDIS_FOCUS != 0) {
                p.accent
            } else {
                p.button_border
            };
            if crate::native::aero_shapes() {
                // Windows 7's button: rounded and softly lit from above.
                let top = look::blend(0x00ff_ffff, face, 9);
                let radius = 3.0 * crate::app_ui::scale();
                look::rounded(
                    draw.hdc,
                    &rect,
                    radius,
                    under(window),
                    [top, face],
                    edge,
                    1.0,
                );
            } else {
                outline(draw.hdc, &rect, edge, face);
            }
            let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE | prefix;
            look::text(draw.hdc, font, ink, &rect, &label, format);
            if state & CDIS_FOCUS != 0 && cues {
                let inner = RECT {
                    left: rect.left + 3,
                    top: rect.top + 3,
                    right: rect.right - 3,
                    bottom: rect.bottom - 3,
                };
                // SAFETY: The DC belongs to this draw request.
                unsafe {
                    SetTextColor(draw.hdc, p.text);
                    SetBkColor(draw.hdc, face);
                    windows_sys::Win32::Graphics::Gdi::DrawFocusRect(draw.hdc, &raw const inner);
                }
            }
        }
        _ => return CDRF_DODEFAULT as LRESULT,
    }
    CDRF_SKIPDEFAULT as LRESULT
}
/// The colour around a control's rounded corners: the window's command bar
/// below the line its window marks (`V7Footer`), else the window colour.
fn under(control: HWND) -> COLORREF {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetParent, GetWindowRect};
    let p = palette();
    // SAFETY: Queries of a live control and its parent on this thread.
    unsafe {
        let parent = GetParent(control);
        let footer = GetPropW(parent, windows_sys::core::w!("V7Footer")) as isize as i32;
        let mut rect = RECT::default();
        GetWindowRect(control, &raw mut rect);
        let mut corner = windows_sys::Win32::Foundation::POINT {
            x: rect.left,
            y: rect.top,
        };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(parent, &raw mut corner);
        if footer > 0 && corner.y >= footer {
            p.bar
        } else {
            p.window
        }
    }
}
fn font_of(window: HWND) -> windows_sys::Win32::Graphics::Gdi::HFONT {
    // SAFETY: WM_GETFONT on a live control returns its font handle or null.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(window, 0x0031, 0, 0) as _ }
}
fn focus(dc: HDC, area: &RECT, label: &str, font: windows_sys::Win32::Graphics::Gdi::HFONT) {
    let (width, height) = look::Look::extent(font, &label.replace('&', ""));
    let top = i32::midpoint(area.top, area.bottom) - height / 2 - 1;
    let rect = RECT {
        left: area.left - 1,
        top,
        right: (area.left + width + 1).min(area.right),
        bottom: top + height + 2,
    };
    let p = palette();
    // SAFETY: The DC belongs to the caller's draw request.
    unsafe {
        SetTextColor(dc, p.text);
        SetBkColor(dc, p.window);
        windows_sys::Win32::Graphics::Gdi::DrawFocusRect(dc, &raw const rect);
    }
}
/// A one-pixel `edge` around `face`.
pub(crate) fn outline(dc: HDC, rect: &RECT, edge: COLORREF, face: COLORREF) {
    look::fill(dc, rect, edge);
    let inner = RECT {
        left: rect.left + 1,
        top: rect.top + 1,
        right: rect.right - 1,
        bottom: rect.bottom - 1,
    };
    look::fill(dc, &inner, face);
}
/// The frame of a dark composite list (a column header over a list box),
/// shaped like the fields (`field_radius`).
pub(crate) fn panel(dc: HDC, rect: &RECT, list: HWND, edge: COLORREF) {
    let p = palette();
    let radius = field_radius(list);
    if radius > 0.0 {
        look::rounded(dc, rect, radius, p.window, [p.well; 2], edge, 1.0);
    } else {
        outline(dc, rect, edge, p.well);
    }
}
/// A dark check box: a framed square, accent-filled with a white tick when on.
fn check_box(dc: HDC, rect: &RECT, checked: bool, hot: bool, disabled: bool) {
    let p = palette();
    if checked && !disabled {
        look::fill(dc, rect, if hot { p.heading } else { p.accent });
        let k = crate::app_ui::scale();
        let (w, h) = (
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        );
        let under = if hot { p.heading } else { p.accent };
        look::raster(dc, rect, under, &|x, y| {
            let a = look::segment_distance(x, y, (w * 0.22, h * 0.52), (w * 0.42, h * 0.72));
            let b = look::segment_distance(x, y, (w * 0.42, h * 0.72), (w * 0.78, h * 0.3));
            ((0.75 * k + 0.5 - a.min(b)).clamp(0.0, 1.0), hex(0xff_ff_ff))
        });
    } else {
        let edge = if hot && !disabled {
            p.thumb_hot
        } else {
            p.muted
        };
        outline(dc, rect, edge, p.input);
        if checked {
            let inner = RECT {
                left: rect.left + 3,
                top: rect.top + 3,
                right: rect.right - 3,
                bottom: rect.bottom - 3,
            };
            look::fill(dc, &inner, p.muted);
        }
    }
}
fn column_header(draw: &NMCUSTOMDRAW) -> LRESULT {
    use windows_sys::Win32::UI::Controls::{HDI_TEXT, HDITEMW, HDM_GETITEMW};
    let p = palette();
    if draw.dwDrawStage == CDDS_PREPAINT {
        let mut client = RECT::default();
        // SAFETY: Query of the live header into a local.
        unsafe {
            GetClientRect(draw.hdr.hwndFrom, &raw mut client);
        }
        look::fill(draw.hdc, &client, p.header);
        return (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as LRESULT;
    }
    if draw.dwDrawStage == CDDS_POSTPAINT {
        header_corners(draw.hdr.hwndFrom, draw.hdc, &p);
        return CDRF_DODEFAULT as LRESULT;
    }
    if draw.dwDrawStage != CDDS_ITEMPREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let mut text = [0_u16; 64];
    let mut item = HDITEMW {
        mask: HDI_TEXT,
        pszText: text.as_mut_ptr(),
        cchTextMax: 64,
        // SAFETY: The remaining HDITEMW fields are plain data or null pointers.
        ..unsafe { core::mem::zeroed() }
    };
    // SAFETY: The header fills the live item and its text buffer.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
            draw.hdr.hwndFrom,
            HDM_GETITEMW,
            draw.dwItemSpec,
            (&raw mut item) as isize,
        );
    }
    let length = text.iter().position(|c| *c == 0).unwrap_or(0);
    let label = alloc::string::String::from_utf16_lossy(text.get(..length).unwrap_or_default());
    let rect = draw.rc;
    look::fill(draw.hdc, &rect, p.header);
    let divider = RECT {
        left: rect.right - 1,
        ..rect
    };
    look::fill(draw.hdc, &divider, p.rule);
    // Titles line up with the rows' text: a gap in, plus the highlight's
    // inset for the first column.
    let first = if draw.dwItemSpec == 0 {
        crate::native::row_inset()
    } else {
        0
    };
    let area = RECT {
        left: rect.left + look::space(look::GAP) + first,
        right: rect.right - look::space(look::TIGHT),
        ..rect
    };
    look::text(
        draw.hdc,
        font_of(draw.hdr.hwndFrom),
        p.muted,
        &area,
        &label,
        look::LINE,
    );
    CDRF_SKIPDEFAULT as LRESULT
}

/// A column header inside a rounded list frame (Windows 7 dark) paints the
/// frame's top corners over its own square ones.
fn header_corners(header: HWND, dc: HDC, p: &Palette) {
    let radius = field_radius(header);
    let Some(frame) = frame_rect(header).filter(|_| radius > 0.0) else {
        return;
    };
    // SAFETY: Queries of the live header and its parent into locals.
    let origin = unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetParent, GetWindowRect};
        let mut rect = RECT::default();
        GetWindowRect(header, &raw mut rect);
        let mut corner = windows_sys::Win32::Foundation::POINT {
            x: rect.left,
            y: rect.top,
        };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(GetParent(header), &raw mut corner);
        corner
    };
    // The frame in the header's own coordinates.
    let shape = RECT {
        left: frame.left - origin.x,
        top: frame.top - origin.y,
        right: frame.right - origin.x,
        bottom: frame.bottom - origin.y,
    };
    let size = radius as i32 + 2;
    let mut client = RECT::default();
    // SAFETY: Query of the live header into a local.
    unsafe {
        GetClientRect(header, &raw mut client);
    }
    for left in [client.left, client.right - size] {
        let clip = RECT {
            left,
            top: client.top,
            right: left + size,
            bottom: client.top + size,
        };
        look::rounded_part(
            dc,
            &shape,
            &clip,
            radius,
            p.window,
            [p.header; 2],
            p.border,
            1.0,
        );
    }
}
/// Paint the face of a drop-down list (`COMBOBOX`) or spin button
/// (`msctls_updown32`) ourselves in dark mode; light mode keeps Windows'.
pub(crate) fn subclass(control: HWND) {
    // SAFETY: Replaces the procedure of a live control of this thread; the
    // previous one is kept in a property for chaining.
    unsafe {
        if !GetPropW(control, windows_sys::core::w!("V7Proc")).is_null() {
            return;
        }
        let previous = GetWindowLongPtrW(control, GWLP_WNDPROC);
        SetPropW(
            control,
            windows_sys::core::w!("V7Proc"),
            previous as *mut core::ffi::c_void,
        );
        SetWindowLongPtrW(
            control,
            GWLP_WNDPROC,
            face_procedure as *const () as usize as isize,
        );
    }
}
unsafe extern "system" fn face_procedure(
    window: HWND,
    message: u32,
    word: usize,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: The property holds the control's original procedure.
    unsafe {
        let previous = GetPropW(window, windows_sys::core::w!("V7Proc"));
        let previous: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC =
            core::mem::transmute(previous);
        if dark() {
            match message {
                WM_PAINT => {
                    let mut paint: PAINTSTRUCT = core::mem::zeroed();
                    let dc = BeginPaint(window, &raw mut paint);
                    buffered_face(window, dc);
                    EndPaint(window, &raw const paint);
                    return 0;
                }
                WM_PRINTCLIENT => {
                    face(window, word as HDC);
                    return 0;
                }
                WM_ERASEBKGND => return 1,
                _ => {}
            }
        }
        let result = CallWindowProcW(previous, window, message, word, long);
        // Hover and focus changes repaint the custom face. Every mouse
        // move repainted it, a flicker while the pointer rested on it:
        // the face changes only when the pointer comes and goes.
        let hot = HOT.load(Ordering::Relaxed);
        let changed = match message {
            // WM_MOUSEMOVE: the pointer came; WM_MOUSELEAVE follows its leaving.
            0x0200 => {
                if hot != window {
                    HOT.store(window, Ordering::Relaxed);
                    let mut track =
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                            cbSize: core::mem::size_of::<
                                windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT,
                            >() as u32,
                            dwFlags: windows_sys::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE,
                            hwndTrack: window,
                            dwHoverTime: 0,
                        };
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(
                        &raw mut track,
                    );
                }
                hot != window
            }
            0x02a3 | 0x0082 => {
                // WM_MOUSELEAVE, WM_NCDESTROY
                if hot == window {
                    HOT.store(ptr::null_mut(), Ordering::Relaxed);
                }
                message == 0x02a3
            }
            // Focus set and lost, a click released.
            0x0007 | 0x0008 | 0x0202 => true,
            _ => false,
        };
        if dark() && changed {
            InvalidateRect(window, ptr::null(), 0);
        }
        result
    }
}
/// The subclassed control under the pointer, if any: its face is hot.
static HOT: core::sync::atomic::AtomicPtr<core::ffi::c_void> =
    core::sync::atomic::AtomicPtr::new(ptr::null_mut());
/// The face drawn off screen, then shown at once: the frame, the entry
/// (the parent's owner drawing) and the chevron each painted on their own
/// showed as a flicker.
fn buffered_face(window: HWND, dc: HDC) {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, SRCCOPY,
        SelectObject,
    };
    let mut rect = RECT::default();
    // SAFETY: GDI objects made here are selected out and deleted before
    // returning; `dc` is the caller's live paint DC.
    unsafe {
        GetClientRect(window, &raw mut rect);
        let (width, height) = (rect.right, rect.bottom);
        let memory = CreateCompatibleDC(dc);
        let bitmap = if memory.is_null() || width <= 0 || height <= 0 {
            ptr::null_mut()
        } else {
            CreateCompatibleBitmap(dc, width, height)
        };
        if bitmap.is_null() {
            if !memory.is_null() {
                DeleteDC(memory);
            }
            face(window, dc);
            return;
        }
        let old = SelectObject(memory, bitmap);
        face(window, memory);
        BitBlt(dc, 0, 0, width, height, memory, 0, 0, SRCCOPY);
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
    }
}
fn face(window: HWND, dc: HDC) {
    let p = palette();
    let mut rect = RECT::default();
    // SAFETY: Queries of the live control into locals.
    let (focused, hot) = unsafe {
        GetClientRect(window, &raw mut rect);
        let mut cursor = windows_sys::Win32::Foundation::POINT::default();
        windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&raw mut cursor);
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut cursor);
        let inside = cursor.x >= rect.left
            && cursor.x < rect.right
            && cursor.y >= rect.top
            && cursor.y < rect.bottom;
        (
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == window,
            inside,
        )
    };
    if class_is(window, "ComboBox") {
        combo_face(window, dc, &rect, focused, hot, &p);
    } else {
        spin_face(window, dc, &rect, hot, &p);
    }
}
#[allow(clippy::too_many_lines)] // Frame, entry and chevron of one face.
fn combo_face(window: HWND, dc: HDC, rect: &RECT, focused: bool, hot: bool, p: &Palette) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, SendMessageW,
    };
    // SAFETY: Current selection text of the live combo box, into a sized buffer.
    let (label, enabled) = unsafe {
        let index = SendMessageW(window, CB_GETCURSEL, 0, 0);
        let mut label = alloc::string::String::new();
        if index >= 0 {
            let length = SendMessageW(window, CB_GETLBTEXTLEN, index as usize, 0);
            if (0..1024).contains(&length) {
                let mut buffer = alloc::vec![0_u16; length as usize + 1];
                SendMessageW(
                    window,
                    CB_GETLBTEXT,
                    index as usize,
                    buffer.as_mut_ptr() as isize,
                );
                label = alloc::string::String::from_utf16_lossy(
                    buffer.get(..length as usize).unwrap_or_default(),
                );
            }
        }
        (label, IsWindowEnabled(window) != 0)
    };
    let edge = if focused || hot {
        p.thumb_hot
    } else {
        p.border
    };
    let fill = if hot { p.button_hot } else { p.input };
    if crate::native::aero_shapes() {
        // Windows 7 rounds a drop-down list's corners like a button's.
        let radius = 3.0 * crate::app_ui::scale();
        look::rounded(dc, rect, radius, under(window), [fill, fill], edge, 1.0);
    } else {
        outline(dc, rect, edge, fill);
    }
    let arrow = crate::app_ui::px(16);
    let mut text = RECT {
        left: rect.left + crate::app_ui::px(5),
        top: rect.top + 2,
        right: rect.right - arrow,
        bottom: rect.bottom - 2,
    };
    if focused {
        let band = RECT {
            left: rect.left + 2,
            right: rect.right - arrow,
            ..text
        };
        look::fill(dc, &band, p.selection);
        text.left = band.left + crate::app_ui::px(3);
    }
    // SAFETY: Style query of the live combo box.
    let owner_drawn = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } & 0x0010 != 0;
    if owner_drawn {
        // The window draws the entry (icons): ask it, as Windows would.
        owner_face(window, dc, &text, focused);
    } else {
        let font = font_of(window);
        look::text(
            dc,
            font,
            if enabled { p.text } else { p.muted },
            &text,
            &label,
            look::LINE,
        );
    }
    let chevron = RECT {
        left: rect.right - arrow,
        top: rect.top + 1,
        right: rect.right - 1,
        bottom: rect.bottom - 1,
    };
    let under = if hot { p.button_hot } else { p.input };
    self::chevron(dc, &chevron, under, p.muted, true);
}
/// The selected entry of an owner-drawn drop-down, drawn by its parent
/// (`WM_DRAWITEM` with `ODS_COMBOBOXEDIT`).
fn owner_face(window: HWND, dc: HDC, rect: &RECT, focused: bool) {
    use windows_sys::Win32::UI::Controls::{
        DRAWITEMSTRUCT, ODS_COMBOBOXEDIT, ODS_FOCUS, ODS_SELECTED,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CB_GETCURSEL, GetDlgCtrlID, GetParent, SendMessageW, WM_DRAWITEM,
    };
    // SAFETY: Queries of the live combo box; the structure and DC outlive
    // the synchronous request to its parent.
    unsafe {
        let index = SendMessageW(window, CB_GETCURSEL, 0, 0);
        if index < 0 {
            return;
        }
        let id = GetDlgCtrlID(window);
        let state = ODS_COMBOBOXEDIT | if focused { ODS_SELECTED | ODS_FOCUS } else { 0 };
        let item = DRAWITEMSTRUCT {
            CtlType: 3, // ODT_COMBOBOX
            CtlID: id as u32,
            itemID: index as u32,
            itemAction: 1, // ODA_DRAWENTIRE
            itemState: state,
            hwndItem: window,
            hDC: dc,
            rcItem: *rect,
            itemData: 0,
        };
        SendMessageW(
            GetParent(window),
            WM_DRAWITEM,
            id as usize,
            (&raw const item) as isize,
        );
    }
}
/// A small anti-aliased chevron, pointing down (or up), centred in `rect`.
fn chevron(dc: HDC, rect: &RECT, under: COLORREF, color: COLORREF, down: bool) {
    let k = crate::app_ui::scale();
    let (w, h) = (
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    );
    let (cx, cy) = (w / 2.0, h / 2.0);
    let (rise, half) = (2.0 * k, 4.0 * k);
    let tip = if down { cy + rise } else { cy - rise };
    let back = if down { cy - rise } else { cy + rise };
    look::raster(dc, rect, under, &|x, y| {
        let a = look::segment_distance(x, y, (cx - half, back), (cx, tip));
        let b = look::segment_distance(x, y, (cx, tip), (cx + half, back));
        ((0.6 * k + 0.5 - a.min(b)).clamp(0.0, 1.0), color)
    });
}
fn spin_face(window: HWND, dc: HDC, rect: &RECT, hot: bool, p: &Palette) {
    let face = if hot { p.button_hot } else { p.button };
    if crate::native::aero_shapes() {
        let radius = look::space(look::RADIUS) as f32;
        look::rounded(
            dc,
            rect,
            radius,
            under(window),
            [face; 2],
            p.button_border,
            1.0,
        );
    } else {
        outline(dc, rect, p.button_border, face);
    }
    let middle = i32::midpoint(rect.top, rect.bottom);
    let upper = RECT {
        left: rect.left + 1,
        top: rect.top + 1,
        right: rect.right - 1,
        bottom: middle,
    };
    let lower = RECT {
        top: middle + 1,
        bottom: rect.bottom - 1,
        ..upper
    };
    let rule = RECT {
        top: middle,
        bottom: middle + 1,
        ..upper
    };
    look::fill(dc, &rule, p.button_border);
    chevron(dc, &upper, face, p.text, false);
    chevron(dc, &lower, face, p.text, true);
}

/// Mark a text field or list for a one-pixel frame painted by its parent
/// (`frames`) instead of the native client edge, so its border follows the
/// theme on every Windows version.
pub(crate) fn field(control: HWND) {
    // SAFETY: A scalar property on a live control.
    unsafe {
        SetPropW(control, windows_sys::core::w!("V7Field"), 1_usize as _);
    }
}
pub(crate) fn is_field(control: HWND) -> bool {
    // SAFETY: Read-only scalar property.
    unsafe { !GetPropW(control, windows_sys::core::w!("V7Field")).is_null() }
}
/// Where `look::positions` put a field's frame: its rectangle in parent
/// client pixels, packed as four 16-bit values.
pub(crate) fn set_frame(control: HWND, [x, y, width, height]: [i32; 4]) {
    let pack = |value: i32| u64::from(value.clamp(0, 0xffff) as u16);
    let packed = pack(x) | pack(y) << 16 | pack(x + width) << 32 | pack(y + height) << 48;
    // SAFETY: A scalar property on a live control.
    unsafe {
        SetPropW(
            control,
            windows_sys::core::w!("V7Frame"),
            packed as usize as *mut core::ffi::c_void,
        );
    }
}
fn frame_rect(control: HWND) -> Option<RECT> {
    // SAFETY: Read-only scalar property.
    let packed = unsafe { GetPropW(control, windows_sys::core::w!("V7Frame")) } as usize as u64;
    if packed == 0 {
        return None;
    }
    let part = |shift: u32| i32::from((packed >> shift) as u16);
    Some(RECT {
        left: part(0),
        top: part(16),
        right: part(32),
        bottom: part(48),
    })
}
/// The rectangle inside a field's frame where `look::positions` puts the
/// control itself: one pixel in; a one-line edit also centred vertically
/// with a small margin, as the native client edge left it.
pub(crate) fn field_inner(control: HWND, [x, y, width, height]: [i32; 4]) -> [i32; 4] {
    use windows_sys::Win32::UI::WindowsAndMessaging::ES_MULTILINE;
    // SAFETY: Style query of a live control.
    let style = unsafe { GetWindowLongPtrW(control, GWL_STYLE) } as u32;
    if class_is(control, "Edit") && style & ES_MULTILINE as u32 == 0 {
        // The text starts a small step in from the frame, as Windows' own
        // text boxes leave it, clear of the rounded corners.
        let text = crate::scroll::line_height(control) + 2;
        let margin = look::space(look::TIGHT) + crate::app_ui::px(2);
        let top = y + (height - text).max(2) / 2;
        return [x + margin, top, width - 2 * margin, text.min(height - 2)];
    }
    if class_is(control, "ListBox") {
        let (across, down) = list_padding();
        return [x + across, y + down, width - 2 * across, height - 2 * down];
    }
    [x + 1, y + 1, width - 2, height - 2]
}
/// Where a dark list sits inside its frame: (left and right, top and
/// bottom). Its rows then inset their highlight (`native::row`) so that the
/// first row's highlight is as far from the frame on every side, and the
/// list clears the frame's rounded corners.
pub(crate) fn list_padding() -> (i32, i32) {
    let pad = look::space(look::TIGHT);
    let across = crate::app_ui::px(2);
    (across, pad + 1)
}
/// A dark field's corner radius in pixels: Windows 7's rounded shapes
/// (`native::aero_shapes`), square elsewhere. Text boxes take the buttons'
/// radius; a list's frame is concentric with the rounded rows inside it
/// (their radius plus the distance between them and the frame's edge).
pub(crate) fn field_radius(control: HWND) -> f32 {
    if !crate::native::aero_shapes() {
        return 0.0;
    }
    let mut radius = look::space(look::RADIUS);
    if class_is(control, "ListBox") || class_is(control, "SysHeader32") {
        radius += list_padding().1;
    }
    radius as f32
}
/// Paint the frames of `parent`'s visible field children (`field`): the
/// field's colour inside, a one-pixel edge (the accent while focused).
pub(crate) fn frames(parent: HWND, dc: HDC) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_CHILD, GW_HWNDNEXT, GetWindow, IsWindowVisible,
    };
    let p = palette();
    // SAFETY: Bounded walk over the live children of `parent`.
    unsafe {
        let mut child = GetWindow(parent, GW_CHILD);
        for _ in 0..512 {
            if child.is_null() {
                break;
            }
            if is_field(child)
                && IsWindowVisible(child) != 0
                && let Some(rect) = frame_rect(child)
            {
                let focused = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == child;
                let inside = if class_is(child, "ListBox") {
                    p.well
                } else {
                    p.input
                };
                let edge = if focused { p.accent } else { p.border };
                let radius = field_radius(child);
                if radius > 0.0 {
                    // Windows 7's text box and list: rounded like its
                    // buttons, the accent edge while focused.
                    look::rounded(dc, &rect, radius, under(child), [inside; 2], edge, 1.0);
                } else {
                    outline(dc, &rect, edge, inside);
                }
            }
            child = GetWindow(child, GW_HWNDNEXT);
        }
    }
}
/// The frame moved with the focus: repaint the parent around `control`.
pub(crate) fn focus_moved(control: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetParent;
    if !is_field(control) {
        return;
    }
    if let Some(rect) = frame_rect(control) {
        // SAFETY: The parent of a live control repaints its frame.
        unsafe {
            InvalidateRect(GetParent(control), &raw const rect, 1);
        }
    }
}
