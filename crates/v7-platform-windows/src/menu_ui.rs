//! The ☰ application menu and the terminal context menu: a native
//! `TrackPopupMenuEx` menu whose items are owner-drawn.
//!
//! The menu stays a real Win32 menu: its own modal loop, keyboard navigation,
//! access keys (`WM_MENUCHAR`), item strings and `MSAAMENUINFO` names, so menu
//! text queries and screen readers keep working. Only the pixels are ours:
//! - Windows 7 Aero and Basic: a white menu with a slim blue band naming the app
//!   and its version, 16 px colour icons and Explorer's selection gloss;
//! - Windows 7 Classic: the same layout in system colours, the band in the
//!   active-caption gradient;
//! - Windows 8 and later: dark when the app UI theme (`window-theme`) is dark
//!   (the terminal's colours when they are dark: the shipped Windows 10 dark
//!   menu), Windows' light menu colours otherwise, with a quiet name row
//!   instead of the band. A dark theme uses this menu on Windows 7 too.
//!
//! High Contrast keeps the plain system menu.
//!
//! The band or name row is an owner-drawn separator (`MFT_SEPARATOR`): Windows
//! measures and draws it like any owner-drawn item, but never selects it, so
//! the arrow keys skip it and accessibility reports a separator, not an item.
// Native HWND dimensions, pixel geometry and bounded control indices use Win32
// scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
#[path = "menu_buffer.rs"]
mod buffer;
use crate::app_ui::{Ink, dark, px, scale};
use crate::look::{self, wide};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use v7_core::{
    app_menu,
    bindings::{Action, Bindings},
    menu_icon::{self, Glyph},
    profile_menu,
    profiles::Profiles,
};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_3DHILIGHT, COLOR_3DSHADOW, COLOR_ACTIVECAPTION, COLOR_CAPTIONTEXT,
        COLOR_GRADIENTACTIVECAPTION, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
        COLOR_MENU, COLOR_MENUTEXT, ClientToScreen, CreateFontIndirectW, CreateSolidBrush,
        DT_END_ELLIPSIS, DT_HIDEPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteObject, GetDC,
        GetTextMetricsW, HDC, HFONT, LOGFONTW, ReleaseDC, SelectObject, TEXTMETRICW,
    },
    UI::{
        Controls::{
            DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_NOACCEL, ODS_SELECTED,
            ODT_MENU,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DI_NORMAL, DestroyIcon, DestroyMenu, DrawIconEx,
            GetCursorPos, HICON, HMENU, InsertMenuItemW, MENUINFO, MENUITEMINFOW, MF_CHECKED,
            MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MFS_CHECKED, MFS_GRAYED, MFT_OWNERDRAW,
            MFT_SEPARATOR, MIIM_DATA, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, MIIM_SUBMENU,
            MIM_BACKGROUND, MNC_EXECUTE, NONCLIENTMETRICSW, PostMessageW, SPI_GETGRADIENTCAPTIONS,
            SPI_GETNONCLIENTMETRICS, SetForegroundWindow, SetMenuInfo, SetPropW,
            SystemParametersInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_COMMAND,
            WM_DRAWITEM, WM_MEASUREITEM, WM_MENUCHAR, WM_NULL,
        },
    },
};

pub use v7_core::command_ids::{
    BASE, CONTEXT_APP_MENU, CONTEXT_NOTIFY_NEXT, EXTRA_BASE, profile_action, profile_command,
};

/// Where a popup opens and what it shows.
#[derive(Clone, Copy, Debug)]
pub enum Popup {
    /// The ☰ menu, below the ☰.
    App,
    /// The terminal context menu at the pointer; true checks "Notify on Next
    /// Command Finish".
    Context(bool),
    /// The ▾ new-tab dropdown, its top left at this screen point.
    Profiles(i32, i32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Style {
    /// Windows 8 and later.
    Modern,
    /// Windows 7 Aero and Basic.
    Aero,
    /// Windows 7 Classic (system colours, no visual style).
    Classic,
}
#[derive(Clone, Copy, Debug)]
struct Colors {
    surface: COLORREF,
    text: COLORREF,
    keys: COLORREF,
    disabled: COLORREF,
    /// Separator line; Classic adds the etched highlight under it.
    rule: COLORREF,
    etch: Option<COLORREF>,
    /// Modern: the hover pill. Classic: the highlight bar.
    hover: COLORREF,
    hover_text: COLORREF,
    /// Header band, top to bottom (Classic: left to right), and its text.
    band: [COLORREF; 2],
    band_text: COLORREF,
}
impl Colors {
    fn new(style: Style, ink: Ink) -> Self {
        let sys = look::sys;
        match style {
            Style::Aero => Self {
                surface: look::rgb([255, 255, 255]),
                text: sys(COLOR_MENUTEXT),
                keys: look::rgb([109, 109, 109]),
                disabled: look::rgb([160, 160, 160]),
                rule: look::rgb([226, 230, 236]),
                etch: None,
                hover: look::rgb([232, 241, 252]),
                hover_text: sys(COLOR_MENUTEXT),
                band: [look::rgb([120, 172, 224]), look::rgb([52, 108, 182])],
                band_text: look::rgb([255, 255, 255]),
            },
            Style::Classic => {
                // SAFETY: Reads one documented BOOL setting into a local.
                let gradient = unsafe {
                    let mut on = 0_i32;
                    SystemParametersInfoW(SPI_GETGRADIENTCAPTIONS, 0, (&raw mut on).cast(), 0) != 0
                        && on != 0
                };
                let caption = sys(COLOR_ACTIVECAPTION);
                Self {
                    surface: sys(COLOR_MENU),
                    text: sys(COLOR_MENUTEXT),
                    keys: sys(COLOR_MENUTEXT),
                    disabled: sys(COLOR_GRAYTEXT),
                    rule: sys(COLOR_3DSHADOW),
                    etch: Some(sys(COLOR_3DHILIGHT)),
                    hover: sys(COLOR_HIGHLIGHT),
                    hover_text: sys(COLOR_HIGHLIGHTTEXT),
                    band: [
                        caption,
                        if gradient {
                            sys(COLOR_GRADIENTACTIVECAPTION)
                        } else {
                            caption
                        },
                    ],
                    band_text: sys(COLOR_CAPTIONTEXT),
                }
            }
            Style::Modern => {
                // The shipped Windows 10 dark menu (terminal colours), or the
                // native light menu's surface with the same layout.
                let (back, fore) =
                    dark(ink).unwrap_or((look::rgb([255, 255, 255]), look::rgb([0, 0, 0])));
                let is_dark = dark(ink).is_some();
                let mix = |percent| look::blend(fore, back, percent);
                let light = |value: u8| look::rgb([value; 3]);
                Self {
                    surface: if is_dark { mix(13) } else { light(242) },
                    text: fore,
                    keys: if is_dark { mix(56) } else { light(96) },
                    disabled: if is_dark { mix(36) } else { light(160) },
                    rule: if is_dark { mix(24) } else { light(215) },
                    etch: None,
                    hover: if is_dark { mix(23) } else { light(218) },
                    hover_text: fore,
                    band: [fore; 2],
                    band_text: fore,
                }
            }
        }
    }
}

#[repr(C)]
struct Msaa {
    signature: u32,
    length: u32,
    text: *const u16,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Item(Option<Glyph>),
    /// A profile row: its icon (null draws Voyager7's) and whether it is the
    /// default profile, drawn in bold as Windows Terminal does.
    Profile(HICON, bool),
    Separator,
    /// The app name and version above the items (an owner-drawn separator).
    Header,
}
/// Owner-drawn menu item data. `MSAAMENUINFO` comes first, as documented, so
/// screen readers still read the label of an owner-drawn item.
#[repr(C)]
struct Entry {
    msaa: Msaa,
    label: Vec<u16>,
    title: String,
    keys: String,
    kind: Kind,
    images: RefCell<Vec<buffer::Image>>,
}
struct MenuPaint {
    style: Style,
    colors: Colors,
    /// Item text, the app name (semibold) and the version.
    fonts: [HFONT; 3],
    line: i32,
    dpi_scale: f32,
    hover_inset: i32,
    /// Each popup (the menu, then its submenus) and its first entry.
    menus: Vec<(HMENU, usize)>,
    entries: Vec<Entry>,
    icon: HICON,
    draws: Cell<usize>,
    ticks: Cell<i64>,
    worst: Cell<i64>,
    warm_count: Cell<usize>,
    warm_ticks: Cell<i64>,
    warm_worst: Cell<i64>,
}
impl Drop for MenuPaint {
    fn drop(&mut self) {
        // SAFETY: The menu loop that drew with these objects has ended.
        unsafe {
            for font in self.fonts {
                DeleteObject(font);
            }
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
            }
        }
    }
}
static MENU: AtomicPtr<MenuPaint> = AtomicPtr::new(ptr::null_mut());

fn style(owner: HWND) -> Option<Style> {
    if crate::caption::high_contrast() {
        None
    } else if !crate::caption::legacy() || crate::theme::dark() {
        // Dark (`window-theme`) is the flat dark menu on Windows 7 too.
        Some(Style::Modern)
    } else if crate::glass::chrome(owner) == v7_tab_strip::Chrome::Classic {
        Some(Style::Classic)
    } else {
        Some(Style::Aero)
    }
}
/// Item font (Windows 7: the menu font; later: the message font the shipped
/// Windows 10 menu uses), its semibold form and a smaller one for the version.
fn fonts(style: Style) -> ([HFONT; 3], i32) {
    // SAFETY: Plain-data queries and font creation; each LOGFONT is copied.
    unsafe {
        let mut metrics: NONCLIENTMETRICSW = core::mem::zeroed();
        metrics.cbSize = core::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&raw mut metrics).cast(),
            0,
        );
        let mut base: LOGFONTW = if style == Style::Modern {
            metrics.lfMessageFont
        } else {
            metrics.lfMenuFont
        };
        // At the owner window's DPI, not the system's (ADR 0020).
        base.lfHeight = crate::dpi::from_system(base.lfHeight);
        let body = CreateFontIndirectW(&raw const base);
        let mut bold = base;
        let segoe = wide("Segoe UI");
        if bold.lfFaceName.get(..segoe.len()) == Some(segoe.as_slice()) {
            bold.lfFaceName.fill(0);
            for (slot, unit) in bold
                .lfFaceName
                .iter_mut()
                .zip("Segoe UI Semibold".encode_utf16())
            {
                *slot = unit;
            }
        } else {
            bold.lfWeight = 700;
        }
        let bold = CreateFontIndirectW(&raw const bold);
        let mut small = base;
        small.lfHeight = base.lfHeight * 11 / 12;
        let small = CreateFontIndirectW(&raw const small);
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, body);
        let mut text: TEXTMETRICW = core::mem::zeroed();
        GetTextMetricsW(dc, &raw mut text);
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
        ([body, bold, small], text.tmHeight.max(8))
    }
}

#[allow(clippy::too_many_lines)] // Popup resource lifetime brackets the native modal loop.
pub fn menu(
    owner: HWND,
    bindings: &Bindings,
    selection: bool,
    popup: Popup,
    profiles: Option<&Profiles>,
    height: u32,
    ink: Ink,
) {
    let context = !matches!(popup, Popup::App);
    let model = match (popup, profiles) {
        (Popup::App, _) => app_menu::app(bindings, selection),
        // The context menu carries its surface's "Notify on Next Command Finish".
        (Popup::Context(notify_next), profiles) => {
            let mut menu = app_menu::context(bindings, selection, notify_next);
            if let Some(profiles) = profiles {
                profile_menu::extend_context(&mut menu, bindings, profiles);
            }
            menu
        }
        (Popup::Profiles(..), Some(profiles)) => app_menu::Menu {
            items: profile_menu::dropdown(bindings, profiles),
            submenus: Vec::new(),
        },
        (Popup::Profiles(..), None) => return,
    };
    let kind = |flags: u32, action: Option<Action>| -> Kind {
        if flags == MF_SEPARATOR {
            Kind::Separator
        } else if flags & MF_CHECKED != 0 {
            Kind::Item(Some(Glyph::Check))
        } else if let Some(profile) = action.and_then(|a| profile_menu::profile(profiles?, a)) {
            let default = profiles
                .and_then(Profiles::default_profile)
                .is_some_and(|d| d.key == profile.key);
            let icon = profile
                .icon
                .as_ref()
                .map_or(ptr::null_mut(), |icon| crate::profiles::icon(icon, px(16)));
            Kind::Profile(icon, default)
        } else {
            Kind::Item(action.and_then(Glyph::for_action))
        }
    };
    // Flags, command, label and action of each row: the menu's, then each
    // submenu's. A row's command is the ☰ or palette command of its action.
    let row = |item: app_menu::Item| -> Row {
        let flags = if item.action.is_none() {
            MF_SEPARATOR
        } else if item.enabled {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        } | if item.checked { MF_CHECKED } else { 0 };
        (
            flags,
            item.action.and_then(command).unwrap_or(0),
            item.label,
            item.action,
        )
    };
    let opens: Vec<usize> = model.submenus.iter().map(|(at, _)| *at).collect();
    let lists: Vec<Vec<Row>> = core::iter::once(model.items)
        .chain(model.submenus.into_iter().map(|(_, items)| items))
        .map(|items| items.into_iter().map(row).collect())
        .collect();
    let header = usize::from(!context);
    let drawn = style(owner).map(|style| {
        let mut entries = Vec::with_capacity(lists.iter().map(Vec::len).sum::<usize>() + 1);
        let mut starts = Vec::with_capacity(lists.len());
        if !context {
            entries.push(entry("", Kind::Header));
        }
        for list in &lists {
            starts.push(if starts.is_empty() { 0 } else { entries.len() });
            for (flags, _, text, action) in list {
                entries.push(entry(text, kind(*flags, *action)));
            }
        }
        let (fonts, line) = fonts(style);
        Box::new(MenuPaint {
            style,
            draws: Cell::new(0),
            ticks: Cell::new(0),
            worst: Cell::new(0),
            warm_count: Cell::new(0),
            warm_ticks: Cell::new(0),
            warm_worst: Cell::new(0),
            colors: Colors::new(style, ink),
            fonts,
            line,
            dpi_scale: scale(),
            hover_inset: px(4),
            menus: starts
                .into_iter()
                .map(|start| (ptr::null_mut(), start))
                .collect(),
            entries,
            // The band's icon, and the icon of a profile whose own is missing.
            icon: look::app_icon(px(16)),
        })
    });
    // SAFETY: The popups, their copied strings and the owner-draw data live
    // for this synchronous native menu loop; MENU is cleared before they are
    // freed. Destroying the menu destroys the submenus attached to it.
    unsafe {
        let popups: Vec<HMENU> = lists.iter().map(|_| CreatePopupMenu()).collect();
        if popups.iter().any(|p| p.is_null()) {
            for popup in popups.into_iter().filter(|p| !p.is_null()) {
                DestroyMenu(popup);
            }
            return;
        }
        let Some(&menu) = popups.first() else {
            return;
        };
        // Every row with its popup, its position there and the submenu it
        // opens, in entry order.
        let (opens, popups) = (&opens, &popups);
        let rows = lists
            .iter()
            .zip(popups)
            .enumerate()
            .flat_map(|(list, (rows, &popup))| {
                let header = if list == 0 { header } else { 0 };
                rows.iter().enumerate().map(move |(position, row)| {
                    let opens = (list == 0)
                        .then(|| opens.iter().position(|&at| at == position))
                        .flatten()
                        .and_then(|k| popups.get(k + 1).copied());
                    (popup, position + header, row, opens)
                })
            });
        if let Some(paint) = &drawn {
            // Owner-drawn, but each label stays the item's string: menu text
            // queries, automation and native mnemonics keep working.
            let mut entries = paint.entries.iter();
            if !context && let Some(entry) = entries.next() {
                insert_drawn(menu, 0, entry, (MF_SEPARATOR, 0), None);
            }
            for ((popup, at, (flags, id, _, _), opens), entry) in rows.zip(entries) {
                insert_drawn(popup, at, entry, (*flags, *id), opens);
            }
        } else {
            for (popup, _, (flags, id, text, _), opens) in rows {
                let (flags, id) = opens.map_or((*flags, *id), |sub| (MF_POPUP, sub as usize));
                AppendMenuW(popup, flags, id, wide(text).as_ptr());
            }
        }
        let mut brush = ptr::null_mut();
        let drawn = drawn.map(|mut paint| {
            brush = CreateSolidBrush(paint.colors.surface);
            let info = MENUINFO {
                cbSize: core::mem::size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND,
                hbrBack: brush,
                ..core::mem::zeroed()
            };
            for (slot, popup) in paint.menus.iter_mut().zip(popups) {
                slot.0 = *popup;
                SetMenuInfo(*popup, &raw const info);
            }
            Box::into_raw(paint)
        });
        MENU.store(drawn.unwrap_or(ptr::null_mut()), Ordering::Relaxed);
        // Below the ☰: the Windows 7 title-bar ☰, else the left of the row.
        let mut point = crate::title7::button_client(owner)
            .filter(|_| crate::title7::active(owner))
            .map_or(
                POINT {
                    x: 0,
                    y: height as i32,
                },
                |r| POINT {
                    x: r.left,
                    y: r.bottom,
                },
            );
        ClientToScreen(owner, &raw mut point);
        match popup {
            Popup::App => {}
            Popup::Context(_) => {
                GetCursorPos(&raw mut point);
            }
            Popup::Profiles(x, y) => point = POINT { x, y },
        }
        SetForegroundWindow(owner);
        // The dropdown's Alt+click: Alt must not end the menu loop.
        let hook = matches!(popup, Popup::Profiles(..)).then(|| {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowsHookExW(
                windows_sys::Win32::UI::WindowsAndMessaging::WH_MSGFILTER,
                Some(keep_open_on_alt),
                ptr::null_mut(),
                windows_sys::Win32::System::Threading::GetCurrentThreadId(),
            )
        });
        let mut choice = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            owner,
            ptr::null(),
        );
        if let Some(hook) = hook.filter(|h| !h.is_null()) {
            windows_sys::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx(hook);
        }
        if let Popup::Profiles(..) = popup {
            choice = dropdown_choice(choice);
        }
        DestroyMenu(menu);
        MENU.store(ptr::null_mut(), Ordering::Relaxed);
        if let Some(paint) = drawn {
            let metrics = Box::from_raw(paint);
            let mut frequency = 0;
            windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&raw mut frequency);
            if frequency > 0 {
                SetPropW(
                    owner,
                    windows_sys::w!("V7MenuDrawCount"),
                    metrics.draws.get() as _,
                );
                SetPropW(
                    owner,
                    windows_sys::w!("V7MenuDrawUs"),
                    (metrics.ticks.get() * 1_000_000 / frequency) as usize as _,
                );
                SetPropW(
                    owner,
                    windows_sys::w!("V7MenuDrawMaxUs"),
                    (metrics.worst.get() * 1_000_000 / frequency) as usize as _,
                );
            }
            if frequency > 0 {
                SetPropW(
                    owner,
                    windows_sys::w!("V7MenuWarmCount"),
                    metrics.warm_count.get() as _,
                );
                SetPropW(
                    owner,
                    windows_sys::w!("V7MenuWarmUs"),
                    (metrics.warm_ticks.get() * 1_000_000 / frequency) as usize as _,
                );
                SetPropW(
                    owner,
                    windows_sys::w!("V7MenuWarmMaxUs"),
                    (metrics.warm_worst.get() * 1_000_000 / frequency) as usize as _,
                );
            }
            drop(metrics);
            DeleteObject(brush);
        }
        // Native popup dismissal consumes the second press; swallow its queued release too.
        if windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(1) < 0 {
            GetCursorPos(&raw mut point);
            crate::title7::dismissing(owner, point);
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(owner, &raw mut point);
            let (left, right) = crate::caption::app_span();
            // `height` ends the strip; the Aero custom frame's band is above it.
            let band = crate::aero7::band(owner) as i32;
            if point.x >= left && point.x < right && point.y >= band && point.y < height as i32 {
                SetPropW(
                    owner,
                    windows_sys::w!("V7AppMenuDismissLatch"),
                    1_usize as _,
                );
            }
        }
        if choice != 0 {
            PostMessageW(owner, WM_COMMAND, choice as usize, 0);
        }
        PostMessageW(owner, WM_NULL, 0, 0);
    }
}
/// Set when an Alt+click chose a split while Alt is still held: its release
/// then reaches the window, and must not focus the ☰ as a lone Alt would.
static ALT_RELEASE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Whether this Alt release ends a dropdown Alt+click (and clears that).
pub fn take_alt_release() -> bool {
    ALT_RELEASE.swap(false, Ordering::Relaxed)
}
/// The dropdown's message filter: a menu loop ends on Alt (down, or its
/// auto-repeat while held), so Alt+click could never choose a row. The key
/// state still records Alt, which [`dropdown_choice`] reads.
unsafe extern "system" fn keep_open_on_alt(
    code: i32,
    word: usize,
    long: isize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, MSG, MSGF_MENU, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };
    // SAFETY: For WH_MSGFILTER, `long` points at the MSG being filtered.
    unsafe {
        if code == MSGF_MENU as i32 && long != 0 {
            let message = &*(long as *const MSG);
            if matches!(message.message, WM_SYSKEYDOWN | WM_SYSKEYUP) && message.wParam == 0x12 {
                return 1;
            }
        }
        CallNextHookEx(ptr::null_mut(), code, word, long)
    }
}
/// Windows Terminal's dropdown modifiers: Shift opens the profile in a new
/// window, Alt in a split.
fn dropdown_choice(choice: i32) -> i32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_MENU, VK_SHIFT};
    let Some(Action::NewTabProfile(n)) = profile_action(choice as usize) else {
        return choice;
    };
    // SAFETY: Key state of this thread's input; no preconditions.
    let (shift, alt) = unsafe {
        (
            GetKeyState(i32::from(VK_SHIFT)) < 0,
            GetKeyState(i32::from(VK_MENU)) < 0,
        )
    };
    let action = if shift {
        Action::NewWindowProfile(n)
    } else if alt {
        // SAFETY: Live key state; no preconditions.
        let held = unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(i32::from(VK_MENU))
                < 0
        };
        ALT_RELEASE.store(held, Ordering::Relaxed);
        Action::NewSplitProfile(n)
    } else {
        return choice;
    };
    profile_command(action).map_or(choice, |id| id as i32)
}
/// A menu row: flags, command, label and action.
type Row = (u32, usize, String, Option<Action>);
/// The ☰ or palette command id that runs `action` ([`crate::app_ui::action`]).
fn command(action: Action) -> Option<usize> {
    if action == Action::NotifyOnNextCommandFinish {
        return Some(CONTEXT_NOTIFY_NEXT);
    }
    v7_core::command_ids::command(action)
}
/// Insert one owner-drawn item; `opens` makes it open a submenu.
/// # Safety
/// `menu` is a live popup; `entry` outlives the menu loop.
unsafe fn insert_drawn(
    menu: HMENU,
    position: usize,
    entry: &Entry,
    (flags, id): (u32, usize),
    opens: Option<HMENU>,
) {
    let pointer: *const Entry = entry;
    let info = MENUITEMINFOW {
        cbSize: core::mem::size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE
            | MIIM_ID
            | MIIM_STATE
            | MIIM_DATA
            | MIIM_STRING
            | if opens.is_some() { MIIM_SUBMENU } else { 0 },
        fType: MFT_OWNERDRAW
            | if flags & MF_SEPARATOR == 0 {
                0
            } else {
                MFT_SEPARATOR
            },
        fState: if flags & MF_GRAYED == 0 {
            0
        } else {
            MFS_GRAYED
        } | if flags & MF_CHECKED == 0 {
            0
        } else {
            MFS_CHECKED
        },
        wID: id as u32,
        hSubMenu: opens.unwrap_or(ptr::null_mut()),
        dwItemData: pointer as usize,
        dwTypeData: entry.label.as_ptr().cast_mut(),
        // SAFETY: Every other field of the plain C struct is zero.
        ..unsafe { core::mem::zeroed() }
    };
    // SAFETY: The caller guarantees a live menu; the struct is complete.
    unsafe {
        InsertMenuItemW(menu, position as u32, 1, &raw const info);
    }
}
fn entry(text: &str, kind: Kind) -> Entry {
    let label = wide(text);
    let (title, keys) = text.split_once('\t').unwrap_or((text, ""));
    Entry {
        msaa: Msaa {
            signature: 0xAA0D_F00D,
            length: label.len() as u32 - 1,
            text: label.as_ptr(),
        },
        label,
        title: String::from(title),
        keys: String::from(keys),
        kind,
        images: RefCell::new(Vec::with_capacity(4)),
    }
}

/// Owner-draw, measure and mnemonic messages for the open menu.
pub fn menu_message(message: u32, word: WPARAM, long: LPARAM) -> Option<LRESULT> {
    let paint = MENU.load(Ordering::Relaxed);
    if paint.is_null() || !matches!(message, WM_MEASUREITEM | WM_DRAWITEM | WM_MENUCHAR) {
        return None;
    }
    // SAFETY: MENU points at live data only during the synchronous menu loop, and
    // the message structures are supplied by Windows for this call.
    unsafe {
        let paint = &*paint;
        let entry = |data: usize| {
            paint
                .entries
                .iter()
                .position(|e| ptr::eq(e, data as *const Entry))
        };
        match message {
            WM_MEASUREITEM => {
                let measure = &mut *(long as *mut MEASUREITEMSTRUCT);
                if measure.CtlType != ODT_MENU {
                    return None;
                }
                let item = paint.entries.get(entry(measure.itemData)?)?;
                let (width, height) = paint.measure(item);
                measure.itemWidth = width as u32;
                measure.itemHeight = height as u32;
                Some(1)
            }
            WM_DRAWITEM => {
                let draw = &*(long as *const DRAWITEMSTRUCT);
                if draw.CtlType != ODT_MENU {
                    return None;
                }
                let item = paint.entries.get(entry(draw.itemData)?)?;
                let warm = !item.images.borrow().is_empty();
                let start = counter();
                paint.buffered(item, draw);
                let elapsed = counter() - start;
                paint.draws.set(paint.draws.get() + 1);
                paint.ticks.set(paint.ticks.get() + elapsed);
                paint.worst.set(paint.worst.get().max(elapsed));
                if warm {
                    paint.warm_count.set(paint.warm_count.get() + 1);
                    paint.warm_ticks.set(paint.warm_ticks.get() + elapsed);
                    paint.warm_worst.set(paint.warm_worst.get().max(elapsed));
                }
                Some(1)
            }
            _ => {
                let k = paint.menus.iter().position(|m| m.0 == long as HMENU)?;
                let end = paint.menus.get(k + 1).map_or(paint.entries.len(), |m| m.1);
                let range = paint.menus.get(k)?.1..end;
                let key = char::from_u32((word & 0xffff) as u32)?.to_ascii_lowercase();
                let index = paint.entries.get(range)?.iter().position(|e| {
                    matches!(e.kind, Kind::Item(_) | Kind::Profile(..))
                        && e.title
                            .split_once('&')
                            .and_then(|(_, rest)| rest.chars().next())
                            .is_some_and(|c| c.to_ascii_lowercase() == key)
                })?;
                Some(((MNC_EXECUTE as isize) << 16) | index as isize)
            }
        }
    }
}

/// Item layout in logical pixels, relative to the item rectangle.
const ICON_LEFT: i32 = 8;
const TEXT_LEFT: i32 = 36;
const KEYS_RIGHT: i32 = 12;
const KEYS_GAP: i32 = 32;
impl MenuPaint {
    fn row(&self) -> i32 {
        if self.style == Style::Modern {
            // The shipped Windows 10 row: 26 px with Segoe UI 9 pt.
            self.line + px(11)
        } else {
            (self.line + px(9)).max(px(24))
        }
    }
    fn header(&self) -> i32 {
        if self.style == Style::Modern {
            px(30)
        } else {
            px(27)
        }
    }
    fn measure(&self, item: &Entry) -> (i32, i32) {
        match item.kind {
            Kind::Separator => (0, px(9)),
            Kind::Header => {
                let name = look::Look::width(self.fonts[1], "Voyager7");
                let version = look::Look::width(self.fonts[2], env!("CARGO_PKG_VERSION"));
                (px(32) + name + px(24) + version + px(12), self.header())
            }
            Kind::Item(_) | Kind::Profile(..) => {
                let font = self.font(matches!(item.kind, Kind::Profile(_, true)));
                let shown = if matches!(item.kind, Kind::Profile(..)) {
                    item.title.replace("&&", "&")
                } else {
                    item.title.replace('&', "")
                };
                let title = look::Look::width(font, &shown);
                let keys = if item.keys.is_empty() {
                    0
                } else {
                    px(KEYS_GAP) + look::Look::width(self.fonts[0], &item.keys)
                };
                (
                    px(TEXT_LEFT) + title + keys + px(KEYS_RIGHT + 4),
                    self.row(),
                )
            }
        }
    }
    /// The colour under item pixel `(x, y)` of a `width` x `height` item:
    /// the surface, or the selection shape when `selected`.
    fn backdrop(&self, selected: bool, (width, height): (i32, i32), x: f32, y: f32) -> COLORREF {
        let colors = &self.colors;
        if !selected {
            return colors.surface;
        }
        match self.style {
            Style::Classic => colors.hover,
            Style::Modern => {
                // The shipped pill: 4 px in, 1 px from the top and bottom.
                let inset = self.hover_inset;
                let distance = look::rounded_distance(
                    x - inset as f32,
                    y - 1.0,
                    (width - 2 * inset) as f32,
                    (height - 2) as f32,
                    4.0 * self.dpi_scale,
                );
                look::lerp(
                    colors.surface,
                    colors.hover,
                    (0.5 - distance).clamp(0.0, 1.0),
                )
            }
            Style::Aero => {
                // Explorer's selection: a 3 px rounded gloss with a blue border,
                // the full item width (inside the menu's own padding).
                let (gloss_width, gloss_height) = (width as f32, (height - 2) as f32);
                let distance = look::rounded_distance(
                    x,
                    y - 1.0,
                    gloss_width,
                    gloss_height,
                    3.0 * self.dpi_scale,
                );
                let outer = (0.5 - distance).clamp(0.0, 1.0);
                let inner = (0.5 - distance - 1.0).clamp(0.0, 1.0);
                let half = gloss_height / 2.0;
                let down = y - 1.0;
                let body = if down < half {
                    look::lerp(
                        look::rgb([247, 251, 255]),
                        look::rgb([233, 242, 253]),
                        down / half,
                    )
                } else {
                    look::lerp(
                        look::rgb([220, 234, 252]),
                        look::rgb([211, 228, 250]),
                        (down - half) / half,
                    )
                };
                let shape = if outer > 0.0 {
                    look::lerp(look::rgb([165, 196, 233]), body, inner / outer)
                } else {
                    body
                };
                look::lerp(colors.surface, shape, outer)
            }
        }
    }
    fn buffered(&self, item: &Entry, draw: &DRAWITEMSTRUCT) {
        let mut images = item.images.borrow_mut();
        let width = draw.rcItem.right - draw.rcItem.left;
        let height = draw.rcItem.bottom - draw.rcItem.top;
        if images
            .first()
            .is_some_and(|i| i.width != width || i.height != height)
        {
            images.clear();
        }
        let state = draw.itemState & (ODS_SELECTED | ODS_NOACCEL | ODS_DISABLED | ODS_GRAYED);
        if images.is_empty() {
            // Prepare hover and access-key variants during the initial menu
            // paint. Mouse movement then does no rasterization or allocation.
            let base = state & !(ODS_SELECTED | ODS_NOACCEL);
            for flags in [0, ODS_SELECTED, ODS_NOACCEL, ODS_SELECTED | ODS_NOACCEL] {
                if let Some(image) = buffer::Image::new(draw, base | flags) {
                    self.draw(item, &image.drawing(draw));
                    images.push(image);
                }
            }
        }
        if let Some(image) = images.iter().find(|i| i.state == state) {
            image.show(draw);
        } else {
            self.draw(item, draw);
        }
    }
    fn draw(&self, item: &Entry, draw: &DRAWITEMSTRUCT) {
        let (dc, r) = (draw.hDC, draw.rcItem);
        let c = &self.colors;
        let (glyph, profile) = match item.kind {
            Kind::Header => return self.draw_header(dc, r),
            Kind::Separator => return self.draw_separator(dc, r),
            Kind::Item(glyph) => (glyph, None),
            Kind::Profile(icon, bold) => (None, Some((icon, bold))),
        };
        let selected = draw.itemState & ODS_SELECTED != 0;
        let size = (r.right - r.left, r.bottom - r.top);
        if selected && self.style != Style::Classic {
            look::raster(dc, &r, c.surface, &|x, y| {
                (1.0, self.backdrop(true, size, x, y))
            });
        } else {
            look::fill(dc, &r, self.backdrop(selected, size, 0.0, 0.0));
        }
        let off = draw.itemState & (ODS_GRAYED | ODS_DISABLED) != 0;
        let text = if off {
            c.disabled
        } else if selected {
            c.hover_text
        } else {
            c.text
        };
        let keys = if off {
            c.disabled
        } else if selected && self.style == Style::Classic {
            c.hover_text
        } else {
            c.keys
        };
        if let Some(glyph) = glyph {
            self.draw_icon(dc, r, glyph, selected, off);
        }
        if let Some((icon, _)) = profile {
            Self::draw_profile_icon(dc, r, if icon.is_null() { self.icon } else { icon });
        }
        let font = self.font(profile.is_some_and(|(_, bold)| bold));
        let mut format = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
        if draw.itemState & ODS_NOACCEL != 0 {
            format |= DT_HIDEPREFIX;
        }
        let mut label = r;
        label.left += px(TEXT_LEFT);
        label.right -= px(KEYS_RIGHT);
        look::text(dc, font, text, &label, &item.title, format);
        look::text(
            dc,
            self.fonts[0],
            keys,
            &label,
            &item.keys,
            look::LINE | DT_RIGHT,
        );
    }
    fn draw_separator(&self, dc: HDC, r: RECT) {
        let c = &self.colors;
        look::fill(dc, &r, c.surface);
        let middle = i32::midpoint(r.top, r.bottom) - i32::from(c.etch.is_some());
        let (left, right) = match self.style {
            Style::Aero => (r.left + px(TEXT_LEFT - 4), r.right - px(8)),
            _ => (r.left + px(8), r.right - px(8)),
        };
        let mut line = RECT {
            left,
            top: middle,
            right,
            bottom: middle + 1,
        };
        look::fill(dc, &line, c.rule);
        if let Some(etch) = c.etch {
            line.top += 1;
            line.bottom += 1;
            look::fill(dc, &line, etch);
        }
    }
    /// The item's 16 px icon (scaled with the DPI), composited over the row.
    fn draw_icon(&self, dc: HDC, r: RECT, glyph: Glyph, selected: bool, off: bool) {
        let size = px(16);
        let item = (r.right - r.left, r.bottom - r.top);
        let top = r.top + (item.1 - size) / 2;
        let icon = RECT {
            left: r.left + px(ICON_LEFT),
            top,
            right: r.left + px(ICON_LEFT) + size,
            bottom: top + size,
        };
        // A check mark takes the label's ink, like a native menu's.
        let ink = if off {
            Some(self.colors.disabled)
        } else if glyph == Glyph::Check {
            Some(if selected {
                self.colors.hover_text
            } else {
                self.colors.text
            })
        } else {
            None
        };
        let mono = ink.map(|ink| [ink as u8, (ink >> 8) as u8, (ink >> 16) as u8]);
        let (dx, dy) = ((icon.left - r.left) as f32, (icon.top - r.top) as f32);
        look::raster(dc, &icon, self.colors.surface, &|x, y| {
            let under = self.backdrop(selected, item, x + dx, y + dy);
            let (alpha, color) = menu_icon::sample(glyph, size, mono, x as i32, y as i32);
            (1.0, look::lerp(under, look::rgb(color), alpha))
        });
    }
    /// A profile's own icon, 16 px scaled with the DPI.
    /// The item font, or the semibold one for the default profile.
    fn font(&self, bold: bool) -> HFONT {
        let [body, semibold, _] = self.fonts;
        if bold { semibold } else { body }
    }
    fn draw_profile_icon(dc: HDC, r: RECT, icon: HICON) {
        if icon.is_null() {
            return;
        }
        let size = px(16);
        let top = r.top + (r.bottom - r.top - size) / 2;
        // SAFETY: A live icon handle (the cache's or this menu's), drawn into
        // the item's paint DC.
        unsafe {
            DrawIconEx(
                dc,
                r.left + px(ICON_LEFT),
                top,
                icon,
                size,
                size,
                0,
                ptr::null_mut(),
                DI_NORMAL,
            );
        }
    }
    /// Windows 7: the slim band (blue gloss, or the Classic caption gradient)
    /// with the app icon, name and version. Windows 8+: a quiet name row on the
    /// menu surface over a hairline.
    fn draw_header(&self, dc: HDC, r: RECT) {
        let c = &self.colors;
        look::fill(dc, &r, c.surface);
        let modern = self.style == Style::Modern;
        let band = RECT {
            bottom: r.top + if modern { px(26) } else { px(24) },
            ..r
        };
        self.draw_band(dc, band);
        let size = px(16);
        let left = r.left + if modern { px(10) } else { px(8) };
        if !self.icon.is_null() {
            // SAFETY: Our own icon handle, drawn into the menu's paint DC.
            unsafe {
                DrawIconEx(
                    dc,
                    left,
                    band.top + (band.bottom - band.top - size) / 2,
                    self.icon,
                    size,
                    size,
                    0,
                    ptr::null_mut(),
                    DI_NORMAL,
                );
            }
        }
        let (name, version) = if modern {
            (c.text, c.keys)
        } else {
            (c.band_text, c.band_text)
        };
        let mut text = band;
        text.left = left + size + px(6);
        text.right -= if modern { px(12) } else { px(10) };
        look::text(dc, self.fonts[1], name, &text, "Voyager7", look::LINE);
        look::text(
            dc,
            self.fonts[2],
            version,
            &text,
            env!("CARGO_PKG_VERSION"),
            look::LINE | DT_RIGHT,
        );
    }
    /// The header's background: Aero's vertical gloss, Classic's caption
    /// gradient, or on Windows 8+ only a hairline under the name row.
    fn draw_band(&self, dc: HDC, band: RECT) {
        let c = &self.colors;
        match self.style {
            Style::Aero => {
                let rows = (band.bottom - band.top).max(1);
                for y in 0..rows {
                    let line = RECT {
                        top: band.top + y,
                        bottom: band.top + y + 1,
                        ..band
                    };
                    let t = y as f32 / (rows - 1).max(1) as f32;
                    look::fill(dc, &line, look::lerp(c.band[0], c.band[1], t));
                }
            }
            Style::Classic => {
                let columns = (band.right - band.left).max(1);
                for x in 0..columns {
                    let line = RECT {
                        left: band.left + x,
                        right: band.left + x + 1,
                        ..band
                    };
                    let t = x as f32 / columns as f32;
                    look::fill(dc, &line, look::lerp(c.band[0], c.band[1], t));
                }
            }
            Style::Modern => {
                let rule = RECT {
                    left: band.left + px(8),
                    top: band.bottom + px(1),
                    right: band.right - px(8),
                    bottom: band.bottom + px(1) + 1,
                };
                look::fill(dc, &rule, c.rule);
            }
        }
    }
}

fn counter() -> i64 {
    let mut value = 0;
    // SAFETY: QPC writes one counter into our local.
    unsafe {
        windows_sys::Win32::System::Performance::QueryPerformanceCounter(&raw mut value);
    }
    value
}
