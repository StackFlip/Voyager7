//! Native setup dialog. Layout is expressed in dialog units derived from the
//! system message font, so spacing follows the font and system DPI together.
use crate::{
    install::{self, Options, Scope},
    util::{self, wide},
};
use alloc::{format, string::String, vec};
use core::cell::RefCell;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_3DLIGHT, COLOR_BTNFACE, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        CreateFontIndirectW, DeleteObject, FW_BOLD, FillRect, GetDC, GetSysColor, GetSysColorBrush,
        GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, MapWindowPoints, RDW_ALLCHILDREN,
        RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, ReleaseDC, SelectObject,
        SetBkColor, SetTextColor, TEXTMETRICW, UpdateWindow,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Controls::{
            BCM_SETSHIELD, ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx,
            PBM_SETPOS,
        },
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON,
            CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
            ES_AUTOHSCROLL, ES_READONLY, GWL_STYLE, GWLP_USERDATA, GetClientRect, GetDlgCtrlID,
            GetDlgItem, GetDlgItemTextW, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
            GetWindowRect, IDC_ARROW, IDRETRY, IsDialogMessageW, LoadCursorW, MB_ICONERROR,
            MB_RETRYCANCEL, MSG, MessageBoxW, NONCLIENTMETRICSW, PostQuitMessage, SM_CXMENUCHECK,
            SPI_GETHIGHCONTRAST, SPI_GETNONCLIENTMETRICS, SPI_GETWORKAREA, SW_HIDE, SW_SHOW,
            SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SendDlgItemMessageW, SendMessageW,
            SetDlgItemTextW, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW,
            TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_CREATE,
            WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_NCCREATE, WM_PRINTCLIENT, WM_SETFONT,
            WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_GROUP,
            WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
        },
    },
};

// Control IDs. Acceptance probes look up IDOK (1) and IDCANCEL (2); the
// remaining historical IDs (10-41) are kept stable for future probes.
const OK: i32 = 1;
const CANCEL: i32 = 2;
const TITLE: i32 = 10;
const FOLDER: i32 = 11;
const BROWSE: i32 = 12;
const SETTINGS: i32 = 20;
const CONPTY: i32 = 24;
const LAUNCH: i32 = 25;
/// The Nerd Font check box: choice 5 cannot use ID 25, which is Launch.
const NERD_FONT: i32 = 26;
/// The nostalgia pixel font (ANAKRON) check box, choice 6.
const NOSTALGIA_FONT: i32 = 27;
/// The Explorer context menu check box, choice 7 (27 is the pixel font).
const CONTEXT_MENU: i32 = 28;
const PROGRESS: i32 = 30;
const JUST_ME: i32 = 40;
const ALL_USERS: i32 = 41;
const SUBTITLE: i32 = 50;
const HEADINGS: [i32; 3] = [51, 52, 53];
/// Size labels of the component rows (terminal font, Nerd Font, emoji,
/// console host, nostalgia font); IDs are stable, not in row order.
const SIZE_LABELS: [i32; 5] = [55, 56, 57, 60, 62];
const SETTINGS_HINT: i32 = 58;
const SPACE: i32 = 59;
const PATH_HINT: i32 = 61;
/// Controls of the options view, hidden while installing and when done.
const OPTION_IDS: [i32; 22] = [
    11, 12, 20, 21, 22, 23, 24, 26, 27, 28, 40, 41, 51, 52, 53, 55, 56, 57, 58, 59, 60, 62,
];

// Dialog-unit metrics (Windows UX guidelines: 7 DLU minimum margin, 14 DLU
// text boxes and push buttons, 10 DLU check boxes, 50 DLU button width).
const WIDTH: i32 = 272;
const MARGIN: i32 = 10;
const SECTION_GAP: i32 = 10;
const RELATED_GAP: i32 = 4;
const ROW: i32 = 12;
const CHECK: i32 = 10;
const FIELD: i32 = 14;
const BUTTON: i32 = 50;
const SIZE_COLUMN: i32 = 40;
const FOOTER: i32 = 28;
const STYLE: WINDOW_STYLE = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
const EX_STYLE: WINDOW_EX_STYLE = WS_EX_DLGMODALFRAME;
// Static control styles (WinUser.h), without the SystemServices feature.
const SS_RIGHT: u32 = 0x2;
const SS_NOPREFIX: u32 = 0x80;
const SS_PATHELLIPSIS: u32 = 0x8000;
/// Windows' task-dialog main-instruction color, RGB(0, 51, 153).
const INSTRUCTION: u32 = 0x0099_3300;

/// Read-only after creation, so painting stays correct while `State` is
/// mutably borrowed by the synchronous install and its Retry message box.
struct Look {
    body: HFONT,
    title: HFONT,
    heading: HFONT,
    /// Dialog base units in pixels: average character width and line height.
    unit: (i32, i32),
    title_height: i32,
    line: i32,
    contrast: bool,
}
struct State {
    options: Options,
    uninstall: bool,
    finished: bool,
    /// Installed bytes of the core files and each optional payload category.
    sizes: Option<[usize; voyager7_setup::CATEGORIES]>,
}
struct Shared {
    look: Look,
    state: RefCell<State>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Options,
    Progress,
    Done,
}

/// Register the setup window class with the application icon (resource 1) at
/// the system's large and small sizes.
fn register(instance: windows_sys::Win32::Foundation::HMODULE) {
    // SAFETY: Integer resource 1 of this module; the class strings are static.
    unsafe {
        // The application icon (resource 1) at the large and small system sizes.
        let icon = |metric| {
            let size = windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(metric);
            windows_sys::Win32::UI::WindowsAndMessaging::LoadImageW(
                instance,
                core::ptr::without_provenance::<u16>(1),
                windows_sys::Win32::UI::WindowsAndMessaging::IMAGE_ICON,
                size,
                size,
                0,
            )
        };
        let class = windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW {
            cbSize: u32::try_from(core::mem::size_of::<
                windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW,
            >())
            .unwrap_or(0),
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: windows_sys::core::w!("Voyager7Setup"),
            hCursor: LoadCursorW(core::ptr::null_mut(), IDC_ARROW),
            hIcon: icon(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXICON),
            hIconSm: icon(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON),
            ..core::mem::zeroed()
        };
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassExW(&raw const class);
    }
}
pub fn show(options: Options, uninstall: bool) -> u32 {
    let sizes = if uninstall { None } else { component_sizes() };
    let shared = Shared {
        look: Look::new(),
        state: RefCell::new(State {
            options,
            uninstall,
            finished: false,
            sizes,
        }),
    };
    // SAFETY: The registered class and stack-owned state outlive the message loop.
    unsafe {
        let instance = GetModuleHandleW(core::ptr::null());
        register(instance);
        let controls = INITCOMMONCONTROLSEX {
            dwSize: u32::try_from(core::mem::size_of::<INITCOMMONCONTROLSEX>()).unwrap_or(0),
            dwICC: ICC_PROGRESS_CLASS,
        };
        InitCommonControlsEx(&raw const controls);
        // Created hidden; WM_CREATE sizes and centers it from the laid-out content.
        let window = CreateWindowExW(
            EX_STYLE,
            windows_sys::core::w!("Voyager7Setup"),
            windows_sys::core::w!("Voyager7 Setup"),
            STYLE,
            0,
            0,
            0,
            0,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            instance,
            (&raw const shared).cast(),
        );
        if window.is_null() {
            return 1;
        }
        #[cfg(feature = "acceptance")]
        preview(window, &shared);
        ShowWindow(window, SW_SHOWNORMAL);
        SetFocus(GetDlgItem(window, OK));
        let mut message: MSG = core::mem::zeroed();
        // The application owns the intentionally unbounded native message loop.
        loop {
            let status = GetMessageW(&raw mut message, core::ptr::null_mut(), 0, 0);
            if status <= 0 {
                return u32::from(status < 0);
            }
            if IsDialogMessageW(window, &raw const message) != 0 {
                continue;
            }
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: The stack-owned Shared outlives the window. Win32 can reenter
    // this callback; try_borrow prevents overlapping mutable State references.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        if message == WM_DESTROY {
            PostQuitMessage(0);
            return 0;
        }
        let shared = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Shared;
        if let Some(shared) = shared.as_ref()
            && let Some(result) = handle(window, shared, message, w, l)
        {
            return result;
        }
        DefWindowProcW(window, message, w, l)
    }
}
fn handle(window: HWND, shared: &Shared, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    match message {
        WM_CREATE => Some(shared.state.try_borrow().map_or(-1, |state| {
            layout(window, &shared.look, &state);
            0
        })),
        WM_ERASEBKGND | WM_PRINTCLIENT => {
            paint(window, &shared.look, w as HDC);
            Some(1)
        }
        WM_CTLCOLORSTATIC => color(&shared.look, w as HDC, l as HWND),
        WM_COMMAND if w >> 16 == 0 => {
            command(window, shared, i32::try_from(w & 0xffff).unwrap_or(0));
            Some(0)
        }
        _ => None,
    }
}
fn command(window: HWND, shared: &Shared, id: i32) {
    match id {
        OK => {
            if let Ok(mut state) = shared.state.try_borrow_mut() {
                action(window, &mut state);
            }
        }
        CANCEL => unsafe {
            DestroyWindow(window);
        },
        JUST_ME | ALL_USERS => {
            if let Ok(mut state) = shared.state.try_borrow_mut() {
                let scope = if id == ALL_USERS {
                    Scope::AllUsers
                } else {
                    Scope::CurrentUser
                };
                if !state.finished && !state.uninstall && scope != state.options.scope {
                    state.options.scope = scope;
                    let saved =
                        crate::registry::read(scope, crate::registry::KEY, "InstallLocation");
                    state.options.directory = if saved.is_empty() {
                        scope.default_directory()
                    } else {
                        saved
                    };
                    set_text(window, FOLDER, &state.options.directory);
                    shield(window, &state);
                }
            }
        }
        BROWSE => browse(window),
        20 | 21 | CONPTY | NERD_FONT | NOSTALGIA_FONT => {
            if let Ok(state) = shared.state.try_borrow() {
                space(window, &state);
            }
        }
        _ => {}
    }
}

impl Look {
    fn new() -> Self {
        let contrast = unsafe {
            let mut info: HIGHCONTRASTW = core::mem::zeroed();
            info.cbSize = u32::try_from(core::mem::size_of::<HIGHCONTRASTW>()).unwrap_or(0);
            SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, (&raw mut info).cast(), 0) != 0
                && info.dwFlags & HCF_HIGHCONTRASTON != 0
        };
        // SAFETY: Font creation copies the LOGFONT; the screen DC is borrowed
        // only to measure the created fonts and released before returning.
        unsafe {
            let mut metrics: NONCLIENTMETRICSW = core::mem::zeroed();
            metrics.cbSize = u32::try_from(core::mem::size_of::<NONCLIENTMETRICSW>()).unwrap_or(0);
            SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                (&raw mut metrics).cast(),
                0,
            );
            let mut font = metrics.lfMessageFont;
            let body = CreateFontIndirectW(&raw const font);
            let regular = font.lfHeight;
            // Main instruction: the message face at 12pt for the usual 9pt.
            font.lfHeight = regular * 4 / 3;
            let title = CreateFontIndirectW(&raw const font);
            font.lfHeight = regular;
            let segoe = wide("Segoe UI");
            if font.lfFaceName.get(..segoe.len()) == Some(segoe.as_slice()) {
                for (target, source) in font.lfFaceName.iter_mut().zip(wide("Segoe UI Semibold")) {
                    *target = source;
                }
            } else {
                font.lfWeight = i32::try_from(FW_BOLD).unwrap_or(700);
            }
            let heading = CreateFontIndirectW(&raw const font);
            let dc = GetDC(core::ptr::null_mut());
            let previous = SelectObject(dc, body);
            let mut size = core::mem::zeroed();
            let alphabet = wide("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz");
            GetTextExtentPoint32W(dc, alphabet.as_ptr(), 52, &raw mut size);
            let mut text: TEXTMETRICW = core::mem::zeroed();
            GetTextMetricsW(dc, &raw mut text);
            let height = text.tmHeight.max(8);
            SelectObject(dc, title);
            GetTextMetricsW(dc, &raw mut text);
            SelectObject(dc, previous);
            ReleaseDC(core::ptr::null_mut(), dc);
            Self {
                body,
                title,
                heading,
                unit: ((size.cx / 26 + 1) / 2, height),
                title_height: text.tmHeight.max(height),
                line: (height / 16).max(1),
                contrast,
            }
        }
    }
    fn x(&self, units: i32) -> i32 {
        (units * self.unit.0 + 2) / 4
    }
    fn y(&self, units: i32) -> i32 {
        (units * self.unit.1 + 4) / 8
    }
    fn text_width(&self, window: HWND, text: &str) -> i32 {
        let text = wide(&text.replace('&', ""));
        // SAFETY: The window DC is borrowed briefly and released on this thread.
        unsafe {
            let dc = GetDC(window);
            let previous = SelectObject(dc, self.heading);
            let mut size = core::mem::zeroed();
            GetTextExtentPoint32W(
                dc,
                text.as_ptr(),
                i32::try_from(text.len() - 1).unwrap_or(0),
                &raw mut size,
            );
            SelectObject(dc, previous);
            ReleaseDC(window, dc);
            size.cx + 1
        }
    }
}
impl Drop for Look {
    fn drop(&mut self) {
        // SAFETY: The window and its controls are destroyed before Shared drops.
        unsafe {
            DeleteObject(self.body);
            DeleteObject(self.title);
            DeleteObject(self.heading);
        }
    }
}

fn control(
    window: HWND,
    font: HFONT,
    class: &str,
    label: &str,
    style: u32,
    rect: [i32; 4],
    id: i32,
) -> HWND {
    // SAFETY: Parent is live; strings remain alive through the synchronous call.
    unsafe {
        let handle = CreateWindowExW(
            if class == "EDIT" { WS_EX_CLIENTEDGE } else { 0 },
            wide(class).as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            window,
            id as _,
            GetModuleHandleW(core::ptr::null()),
            core::ptr::null(),
        );
        SendMessageW(handle, WM_SETFONT, font as usize, 0);
        handle
    }
}
fn checkbox(window: HWND, look: &Look, label: &str, style: u32, rect: [i32; 4], id: i32, on: bool) {
    let handle = control(
        window,
        look.body,
        "BUTTON",
        label,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32 | style,
        rect,
        id,
    );
    unsafe {
        SendMessageW(handle, BM_SETCHECK, usize::from(on), 0);
    }
}
fn label(window: HWND, look: &Look, text: &str, rect: [i32; 4], id: i32) {
    control(window, look.body, "STATIC", text, 0, rect, id);
}
fn heading(window: HWND, look: &Look, text: &str, y: i32, id: i32) {
    let width = look.text_width(window, text);
    control(
        window,
        look.heading,
        "STATIC",
        text,
        0,
        [look.x(MARGIN), y, width, look.unit.1],
        id,
    );
}
/// Lay out every view's controls, hiding those of the progress and done views,
/// then size the window to the options view and center it on the work area.
fn layout(window: HWND, look: &Look, state: &State) {
    let left = look.x(MARGIN);
    let width = look.x(WIDTH - 2 * MARGIN);
    let mut y = look.y(MARGIN);
    let (title, subtitle) = titles(state, View::Options);
    control(
        window,
        look.title,
        "STATIC",
        title,
        SS_NOPREFIX,
        [left, y, width, look.title_height],
        TITLE,
    );
    y += look.title_height + look.y(2);
    let flags = SS_NOPREFIX | SS_PATHELLIPSIS;
    control(
        window,
        look.body,
        "STATIC",
        &subtitle,
        flags,
        [left, y, width, look.unit.1],
        SUBTITLE,
    );
    y += look.unit.1 + look.y(SECTION_GAP);
    let body = y;
    y = if state.uninstall {
        removal(window, look, state, y)
    } else {
        let y = location(window, look, state, y) + look.y(SECTION_GAP);
        let y = components(window, look, state, y) + look.y(SECTION_GAP);
        integration(window, look, state, y)
    };
    done_controls(window, look, state, body);
    footer(window, look, state, y + look.y(MARGIN));
    resize(window, y + look.y(MARGIN) + look.y(FOOTER), look.x(WIDTH));
    space(window, state);
    shield(window, state);
}
fn location(window: HWND, look: &Look, state: &State, top: i32) -> i32 {
    let left = look.x(MARGIN);
    let right = look.x(WIDTH - MARGIN);
    let mut y = top + look.unit.1 + look.y(RELATED_GAP);
    let mut x = left;
    for (id, text, scope) in [
        (JUST_ME, "&Just me", Scope::CurrentUser),
        (ALL_USERS, "&All users (administrator)", Scope::AllUsers),
    ] {
        let width = look.text_width(window, text) + look.x(16);
        let group = if id == JUST_ME { WS_GROUP } else { 0 };
        let radio = control(
            window,
            look.body,
            "BUTTON",
            text,
            WS_TABSTOP | BS_AUTORADIOBUTTON as u32 | group,
            [x, y, width, look.y(CHECK)],
            id,
        );
        unsafe {
            SendMessageW(
                radio,
                BM_SETCHECK,
                usize::from(state.options.scope == scope),
                0,
            );
        }
        x += width + look.x(SECTION_GAP);
    }
    y += look.y(CHECK) + look.y(RELATED_GAP);
    // Created after the radios so it precedes the folder field in z-order: it
    // names the field for accessibility and its mnemonic focuses the field.
    heading(window, look, "Install &location", top, HEADINGS[0]);
    folder(
        window,
        look,
        state,
        [left, y, right - look.x(BUTTON + RELATED_GAP) - left],
        0,
    );
    control(
        window,
        look.body,
        "BUTTON",
        "&Browse…",
        WS_TABSTOP | WS_GROUP,
        [right - look.x(BUTTON), y, look.x(BUTTON), look.y(FIELD)],
        BROWSE,
    );
    y + look.y(FIELD)
}
fn folder(window: HWND, look: &Look, state: &State, [x, y, width]: [i32; 3], style: u32) {
    let rect = [x, y, width, look.y(FIELD)];
    let style = WS_TABSTOP | WS_GROUP | ES_AUTOHSCROLL as u32 | style;
    control(
        window,
        look.body,
        "EDIT",
        &state.options.directory,
        style,
        rect,
        FOLDER,
    );
}
fn components(window: HWND, look: &Look, state: &State, top: i32) -> i32 {
    heading(window, look, "Components", top, HEADINGS[1]);
    let left = look.x(MARGIN);
    let right = look.x(WIDTH - MARGIN);
    let mut y = top + look.unit.1 + look.y(RELATED_GAP);
    let rows = [
        (20, "&Terminal font (Cascadia Mono)", 1, 55),
        (NERD_FONT, "&Nerd Font symbols (Symbols Nerd Font)", 4, 56),
        (21, "&Emoji font (Noto)", 2, 57),
        (NOSTALGIA_FONT, "N&ostalgia pixel font (ANAKRON)", 5, 62),
        (CONPTY, "&Modern console host (recommended)", 3, 60),
    ];
    for (index, (id, text, category, label)) in rows.into_iter().enumerate() {
        // Older systems neither offer nor install the console host.
        if id == CONPTY && !util::modern_console() {
            continue;
        }
        let on = voyager7_setup::category_choice(category)
            .and_then(|choice| state.options.choices.get(choice).copied())
            .unwrap_or(false);
        let width = right - left - look.x(SIZE_COLUMN + RELATED_GAP);
        let group = if index == 0 { WS_GROUP } else { 0 };
        checkbox(
            window,
            look,
            text,
            group,
            [left, y, width, look.y(CHECK)],
            id,
            on,
        );
        if let Some(bytes) = state
            .sizes
            .and_then(|sizes| sizes.get(usize::from(category)).copied())
        {
            let column = look.x(SIZE_COLUMN);
            let rect = [
                right - column,
                y + (look.y(CHECK) - look.unit.1) / 2,
                column,
                look.unit.1,
            ];
            control(
                window,
                look.body,
                "STATIC",
                &megabytes(bytes),
                SS_RIGHT,
                rect,
                label,
            );
        }
        y += look.y(ROW);
    }
    y - look.y(ROW - CHECK)
}
fn integration(window: HWND, look: &Look, state: &State, top: i32) -> i32 {
    heading(window, look, "Integration", top, HEADINGS[2]);
    let left = look.x(MARGIN);
    let width = look.x(WIDTH - 2 * MARGIN);
    let mut y = top + look.unit.1 + look.y(RELATED_GAP);
    for (id, text, group) in [
        (22, "&Start menu shortcut", WS_GROUP),
        (23, "Add to &PATH", 0),
        (
            CONTEXT_MENU,
            "Add 'Open in Voyager7' to the Explorer &context menu",
            0,
        ),
    ] {
        let on = (0..voyager7_setup::CHOICES)
            .find(|&choice| choice_id(choice) == id)
            .and_then(|choice| state.options.choices.get(choice).copied())
            .unwrap_or(false);
        checkbox(
            window,
            look,
            text,
            group,
            [left, y, width, look.y(CHECK)],
            id,
            on,
        );
        y += look.y(ROW);
    }
    y - look.y(ROW - CHECK)
}
fn removal(window: HWND, look: &Look, state: &State, top: i32) -> i32 {
    let left = look.x(MARGIN);
    let width = look.x(WIDTH - 2 * MARGIN);
    heading(window, look, "&Location", top, HEADINGS[0]);
    let mut y = top + look.unit.1 + look.y(RELATED_GAP);
    folder(window, look, state, [left, y, width], ES_READONLY as u32);
    y += look.y(FIELD) + look.y(SECTION_GAP);
    let rect = [left, y, width, look.y(CHECK)];
    checkbox(
        window,
        look,
        "Also remove &settings",
        WS_GROUP,
        rect,
        SETTINGS,
        false,
    );
    y += look.y(CHECK) + look.y(1);
    let indent = checkbox_indent(look);
    let rect = [left + indent, y, width - indent, look.unit.1];
    label(
        window,
        look,
        "Deletes your Voyager7 configuration files.",
        rect,
        SETTINGS_HINT,
    );
    y + look.unit.1
}
/// Horizontal offset of a check box's label: glyph plus half a character.
fn checkbox_indent(look: &Look) -> i32 {
    unsafe { GetSystemMetrics(SM_CXMENUCHECK) + look.unit.0 / 2 }
}
fn done_controls(window: HWND, look: &Look, state: &State, top: i32) {
    let left = look.x(MARGIN);
    let width = look.x(WIDTH - 2 * MARGIN);
    let bar = control(
        window,
        look.body,
        "msctls_progress32",
        "",
        0,
        [left, top, width, look.y(8)],
        PROGRESS,
    );
    unsafe {
        ShowWindow(bar, SW_HIDE);
    }
    if state.uninstall {
        return;
    }
    checkbox(
        window,
        look,
        "Launch &Voyager7",
        WS_GROUP,
        [left, top, width, look.y(CHECK)],
        LAUNCH,
        true,
    );
    let indent = checkbox_indent(look);
    let y = top + look.y(CHECK) + look.y(1);
    let text = "Open a new command prompt to run voyager7 from any folder.";
    label(
        window,
        look,
        text,
        [left + indent, y, width - indent, look.unit.1],
        PATH_HINT,
    );
    for id in [LAUNCH, PATH_HINT] {
        unsafe {
            ShowWindow(GetDlgItem(window, id), SW_HIDE);
        }
    }
}
fn footer(window: HWND, look: &Look, state: &State, top: i32) {
    let right = look.x(WIDTH - MARGIN);
    let (width, height) = (look.x(BUTTON), look.y(FIELD));
    let y = top + (look.y(FOOTER) - height) / 2;
    let ok = right - 2 * width - look.x(RELATED_GAP);
    let text = if state.uninstall {
        "Uninstall"
    } else {
        "Install"
    };
    let style = WS_TABSTOP | WS_GROUP | BS_DEFPUSHBUTTON as u32;
    control(
        window,
        look.body,
        "BUTTON",
        text,
        style,
        [ok, y, width, height],
        OK,
    );
    let rect = [right - width, y, width, height];
    control(
        window, look.body, "BUTTON", "Cancel", WS_TABSTOP, rect, CANCEL,
    );
    if state.sizes.is_some() {
        let left = look.x(MARGIN);
        let y = top + (look.y(FOOTER) - look.unit.1) / 2;
        label(
            window,
            look,
            "",
            [left, y, ok - left - look.x(RELATED_GAP), look.unit.1],
            SPACE,
        );
    }
}
fn resize(window: HWND, height: i32, width: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx;
    // SAFETY: Output rectangles are owned locals; the window is live.
    unsafe {
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        AdjustWindowRectEx(&raw mut frame, STYLE, 0, EX_STYLE);
        let mut work: RECT = core::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let (outer_width, outer_height) = (frame.right - frame.left, frame.bottom - frame.top);
        let x = work.left + (work.right - work.left - outer_width).max(0) / 2;
        let y = work.top + (work.bottom - work.top - outer_height).max(0) / 2;
        SetWindowPos(
            window,
            core::ptr::null_mut(),
            x,
            y,
            outer_width,
            outer_height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// White content area, a gray command area with a hairline separator, and a
/// rule extending each visible section heading, all in system colors.
fn paint(window: HWND, look: &Look, dc: HDC) {
    // SAFETY: The DC belongs to this window's paint or print request.
    unsafe {
        let mut client: RECT = core::mem::zeroed();
        GetClientRect(window, &raw mut client);
        FillRect(dc, &raw const client, GetSysColorBrush(COLOR_WINDOW));
        let footer = RECT {
            top: client.bottom - look.y(FOOTER),
            ..client
        };
        FillRect(dc, &raw const footer, GetSysColorBrush(COLOR_BTNFACE));
        let separator = RECT {
            bottom: footer.top + look.line,
            ..footer
        };
        FillRect(dc, &raw const separator, GetSysColorBrush(COLOR_3DLIGHT));
        for id in HEADINGS {
            let heading = GetDlgItem(window, id);
            // The style bit, not IsWindowVisible: print requests may target a hidden parent.
            let style = GetWindowLongPtrW(heading, GWL_STYLE).cast_unsigned();
            if heading.is_null() || style & WS_VISIBLE as usize == 0 {
                continue;
            }
            let mut rect: RECT = core::mem::zeroed();
            GetWindowRect(heading, &raw mut rect);
            MapWindowPoints(
                core::ptr::null_mut(),
                window,
                (&raw mut rect).cast::<POINT>(),
                2,
            );
            let middle = i32::midpoint(rect.top, rect.bottom);
            let rule = RECT {
                left: rect.right + look.x(RELATED_GAP),
                top: middle,
                right: look.x(WIDTH - MARGIN),
                bottom: middle + look.line,
            };
            FillRect(dc, &raw const rule, GetSysColorBrush(COLOR_3DLIGHT));
        }
    }
}
fn color(look: &Look, dc: HDC, control: HWND) -> Option<LRESULT> {
    // SAFETY: The DC and child handle come from the control's color request.
    unsafe {
        let id = GetDlgCtrlID(control);
        // The read-only uninstall field keeps the standard read-only background.
        if id == FOLDER {
            return None;
        }
        let back = if id == SPACE {
            COLOR_BTNFACE
        } else {
            COLOR_WINDOW
        };
        let text = if id == TITLE && !look.contrast {
            INSTRUCTION
        } else if SIZE_LABELS.contains(&id) || [SETTINGS_HINT, SPACE, PATH_HINT].contains(&id) {
            GetSysColor(COLOR_GRAYTEXT)
        } else {
            GetSysColor(COLOR_WINDOWTEXT)
        };
        SetTextColor(dc, text);
        SetBkColor(dc, GetSysColor(back));
        Some(GetSysColorBrush(back) as LRESULT)
    }
}

fn titles(state: &State, view: View) -> (&'static str, String) {
    let directory = &state.options.directory;
    match (view, state.uninstall) {
        (View::Options, false) => (
            "Install Voyager7",
            "A modern terminal emulator for Windows 7 and later.".into(),
        ),
        (View::Options, true) => (
            "Uninstall Voyager7",
            "Remove Voyager7 from this computer.".into(),
        ),
        (View::Progress, false) => ("Installing Voyager7…", {
            if needs_elevation(state) {
                "Waiting for administrator approval…".into()
            } else {
                format!("Installing to {directory}")
            }
        }),
        (View::Progress, true) => ("Uninstalling Voyager7…", format!("Removing {directory}")),
        (View::Done, false) => ("Voyager7 is installed", format!("Installed in {directory}")),
        (View::Done, true) => ("Voyager7 was uninstalled", {
            if state.options.settings {
                "Your settings were removed.".into()
            } else {
                "Your settings were kept.".into()
            }
        }),
    }
}
fn view(window: HWND, state: &State, view: View) {
    let (title, subtitle) = titles(state, view);
    set_text(window, TITLE, title);
    set_text(window, SUBTITLE, &subtitle);
    let path = state.options.choices.get(3).copied().unwrap_or(false);
    // SAFETY: Missing optional controls yield null handles, which are skipped.
    unsafe {
        for id in OPTION_IDS {
            visible(window, id, view == View::Options);
        }
        visible(window, PROGRESS, view == View::Progress);
        visible(window, LAUNCH, view == View::Done);
        visible(window, PATH_HINT, view == View::Done && path);
        visible(window, CANCEL, view != View::Done);
        let busy = i32::from(view != View::Progress);
        EnableWindow(GetDlgItem(window, OK), busy);
        EnableWindow(GetDlgItem(window, CANCEL), busy);
        if view == View::Done {
            set_text(window, OK, "Finish");
            shield(window, state);
            let mut cancel: RECT = core::mem::zeroed();
            GetWindowRect(GetDlgItem(window, CANCEL), &raw mut cancel);
            MapWindowPoints(
                core::ptr::null_mut(),
                window,
                (&raw mut cancel).cast::<POINT>(),
                2,
            );
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | 1;
            SetWindowPos(
                GetDlgItem(window, OK),
                core::ptr::null_mut(),
                cancel.left,
                cancel.top,
                0,
                0,
                flags,
            );
            SetFocus(GetDlgItem(window, OK));
        }
        RedrawWindow(
            window,
            core::ptr::null(),
            core::ptr::null_mut(),
            RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
}
unsafe fn visible(window: HWND, id: i32, show: bool) {
    unsafe {
        let control = GetDlgItem(window, id);
        if !control.is_null() {
            ShowWindow(control, if show { SW_SHOW } else { SW_HIDE });
        }
    }
}
fn set_text(window: HWND, id: i32, text: &str) {
    unsafe {
        SetDlgItemTextW(window, id, wide(text).as_ptr());
    }
}

fn action(window: HWND, state: &mut State) {
    if state.finished {
        if !state.uninstall && checked(window, LAUNCH) {
            crate::registry::refresh_process_path();
            util::launch_as_user(&format!("{}\\voyager7.exe", state.options.directory));
        }
        unsafe {
            DestroyWindow(window);
        }
        return;
    }
    read_options(window, state);
    view(window, state, View::Progress);
    progress(window, 2);
    // Retry is explicit; a running terminal is never killed.
    loop {
        match install::execute(&state.options, state.uninstall, &mut |percent| {
            progress(window, percent);
        }) {
            Ok(()) => {
                state.finished = true;
                view(window, state, View::Done);
                return;
            }
            Err(code) => {
                let text = wide(&failure(code));
                let title = windows_sys::core::w!("Voyager7 Setup");
                let flags = MB_RETRYCANCEL | MB_ICONERROR;
                if unsafe { MessageBoxW(window, text.as_ptr(), title, flags) } != IDRETRY {
                    break;
                }
            }
        }
    }
    view(window, state, View::Options);
    unsafe {
        SetFocus(GetDlgItem(window, OK));
    }
}
fn failure(code: u32) -> String {
    match code {
        1638 => {
            "Voyager7 is installed in the other scope. Uninstall that copy before changing scope."
                .into()
        }
        1223 => "Administrator approval was cancelled. Retry to request approval again.".into(),
        32 => "Close Voyager7, then choose Retry.".into(),
        _ => format!("Setup failed (Windows error {code}). Retry or cancel."),
    }
}
/// The dialog thread is busy installing, so the bar is repainted directly.
/// Stepping back by one skips the themed bar's timer-driven fill animation.
fn progress(window: HWND, percent: u32) {
    let percent = usize::try_from(percent.min(100)).unwrap_or(100);
    unsafe {
        let bar = GetDlgItem(window, PROGRESS);
        SendMessageW(bar, PBM_SETPOS, percent + 1, 0);
        SendMessageW(bar, PBM_SETPOS, percent, 0);
        UpdateWindow(bar);
    }
}
fn checked(window: HWND, id: i32) -> bool {
    unsafe { SendDlgItemMessageW(window, id, BM_GETCHECK, 0, 0) == 1 }
}
fn needs_elevation(state: &State) -> bool {
    state.options.scope == Scope::AllUsers && !util::elevated().unwrap_or(false)
}
/// Mark the action button with the UAC shield only while pressing it requests
/// elevation: Install or Uninstall for all users. The same button becomes
/// Finish, which only closes setup or starts Voyager7 as the signed-in user.
fn shield(window: HWND, state: &State) {
    let on = LPARAM::from(!state.finished && needs_elevation(state));
    unsafe {
        SendDlgItemMessageW(window, OK, BCM_SETSHIELD, 0, on);
    }
}
fn space(window: HWND, state: &State) {
    let Some(sizes) = state.sizes else {
        return;
    };
    let total = voyager7_setup::required(&sizes, &checked_choices(window));
    set_text(
        window,
        SPACE,
        &format!("Space required: {}", megabytes(total)),
    );
}
fn megabytes(bytes: usize) -> String {
    let tenths = (bytes * 10 + (1 << 19)) >> 20;
    if tenths < 10 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{}.{} MB", tenths / 10, tenths % 10)
    }
}
/// Installed bytes per payload category: the core files plus `uninstall.exe`,
/// then the terminal font, emoji font, modern console host, Nerd Font and
/// nostalgia font groups.
fn component_sizes() -> Option<[usize; voyager7_setup::CATEGORIES]> {
    let bytes = v7_platform_windows::read_file(&util::own_path()).ok()?;
    let (stub, compressed) = voyager7_setup::payload(&bytes).ok()?;
    let data = install::decode(compressed).ok()?;
    voyager7_setup::component_sizes(stub.len(), &data).ok()
}
/// The check box of each install choice, in choice order.
fn choice_id(choice: usize) -> i32 {
    if choice == voyager7_setup::NERD_FONT {
        NERD_FONT
    } else if choice == voyager7_setup::CONTEXT_MENU {
        CONTEXT_MENU
    } else if choice == voyager7_setup::NOSTALGIA_FONT {
        NOSTALGIA_FONT
    } else {
        20 + i32::try_from(choice).unwrap_or(0)
    }
}
/// The current check box states, in choice order.
fn checked_choices(window: HWND) -> [bool; voyager7_setup::CHOICES] {
    let mut choices = [false; voyager7_setup::CHOICES];
    for (index, choice) in choices.iter_mut().enumerate() {
        *choice = checked(window, choice_id(index));
    }
    choices
}
fn read_options(window: HWND, state: &mut State) {
    let mut buffer = vec![0; 32768];
    let count = unsafe { GetDlgItemTextW(window, FOLDER, buffer.as_mut_ptr(), 32768) };
    state.options.directory = String::from_utf16_lossy(buffer.get(..count as usize).unwrap_or(&[]));
    if state.uninstall {
        state.options.settings = checked(window, SETTINGS);
    } else {
        state.options.choices = checked_choices(window);
    }
}

/// Acceptance builds only: open directly in another view for layout captures.
#[cfg(feature = "acceptance")]
fn preview(window: HWND, shared: &Shared) {
    let requested = util::env("VOYAGER7_SETUP_VIEW");
    if requested.starts_with("allusers") {
        unsafe {
            SendDlgItemMessageW(window, JUST_ME, BM_SETCHECK, 0, 0);
            SendDlgItemMessageW(window, ALL_USERS, BM_SETCHECK, 1, 0);
        }
        command(window, shared, ALL_USERS);
    }
    for (view, id) in [("nonerdfont", NERD_FONT), ("noanakron", NOSTALGIA_FONT)] {
        if requested == view {
            // Clear the box as a click would, so the capture shows the
            // updated space total.
            unsafe {
                SendDlgItemMessageW(window, id, BM_SETCHECK, 0, 0);
            }
            command(window, shared, id);
        }
    }
    if requested == "install" {
        command(window, shared, OK);
    }
    if let Ok(mut state) = shared.state.try_borrow_mut() {
        if requested == "progress" {
            view(window, &state, View::Progress);
            progress(window, 40);
        } else if requested.ends_with("done") {
            state.finished = true;
            view(window, &state, View::Done);
        }
    }
    let path = util::env("VOYAGER7_SETUP_CAPTURE");
    if !path.is_empty() {
        capture(window, &path);
        unsafe {
            DestroyWindow(window);
        }
    }
}
/// Render the window and its controls into a 24-bit BMP through `WM_PRINT`,
/// which works in session 0 where screen capture and `PrintWindow` cannot.
#[cfg(feature = "acceptance")]
fn capture(window: HWND, path: &str) {
    use windows_sys::Win32::{
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
            DeleteDC, GdiFlush,
        },
        UI::WindowsAndMessaging::{
            PRF_CHILDREN, PRF_CLIENT, PRF_ERASEBKGND, PRF_NONCLIENT, WM_PRINT,
        },
    };
    unsafe {
        let mut rect: RECT = core::mem::zeroed();
        GetWindowRect(window, &raw mut rect);
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let mut info: BITMAPINFO = core::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: 40,
            biWidth: width,
            biHeight: height,
            biPlanes: 1,
            biBitCount: 24,
            ..core::mem::zeroed()
        };
        let dc = CreateCompatibleDC(core::ptr::null_mut());
        let mut bits = core::ptr::null_mut();
        let bitmap = CreateDIBSection(
            dc,
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            core::ptr::null_mut(),
            0,
        );
        let previous = SelectObject(dc, bitmap);
        let flags = PRF_CHILDREN | PRF_CLIENT | PRF_ERASEBKGND | PRF_NONCLIENT;
        SendMessageW(window, WM_PRINT, dc as usize, flags as LPARAM);
        GdiFlush();
        let stride = usize::try_from((width * 3 + 3) & !3).unwrap_or(0);
        let size = stride * usize::try_from(height).unwrap_or(0);
        let mut file = alloc::vec::Vec::with_capacity(54 + size);
        file.extend(b"BM");
        file.extend(u32::try_from(54 + size).unwrap_or(0).to_le_bytes());
        file.extend([0, 0, 0, 0, 54, 0, 0, 0]);
        file.extend(core::slice::from_raw_parts(
            (&raw const info.bmiHeader).cast::<u8>(),
            40,
        ));
        file.extend(core::slice::from_raw_parts(bits.cast::<u8>(), size));
        let _ = v7_platform_windows::write_file(path, &file);
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}

fn browse(window: HWND) {
    use windows_sys::Win32::UI::Shell::{
        BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
        SHGetPathFromIDListW,
    };
    // SAFETY: COM initializes on the UI thread; shell-owned PIDL is freed once.
    unsafe {
        CoInitializeEx(core::ptr::null(), 2);
        let browse = BROWSEINFOW {
            hwndOwner: window,
            lpszTitle: windows_sys::core::w!("Choose install folder"),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..core::mem::zeroed()
        };
        let item = SHBrowseForFolderW(&raw const browse);
        if !item.is_null() {
            let mut path = [0; 260];
            if SHGetPathFromIDListW(item, path.as_mut_ptr()) != 0 {
                SetDlgItemTextW(window, FOLDER, path.as_ptr());
            }
            let module = GetModuleHandleW(windows_sys::core::w!("ole32.dll"));
            if let Some(address) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
                module,
                c"CoTaskMemFree".as_ptr().cast(),
            ) {
                let free: unsafe extern "system" fn(*const core::ffi::c_void) =
                    core::mem::transmute(address);
                free(item.cast());
            }
        }
        CoUninitialize();
    }
}

// windows-sys binds these exports to combase.dll, which is absent on Windows 7.
// The historical ole32 exports are available on every supported OS.
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const core::ffi::c_void, flags: u32) -> i32;
    fn CoUninitialize();
}
