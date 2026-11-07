use crate::{
    install::{self, Options},
    util::{self, wide},
};
use alloc::{format, vec};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx, PBM_SETPOS},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON,
            CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            DispatchMessageW, ES_AUTOHSCROLL, GWLP_USERDATA, GetDlgItem, GetDlgItemTextW,
            GetMessageW, GetWindowLongPtrW, IDC_ARROW, IDRETRY, IsDialogMessageW, LoadCursorW,
            MB_ICONERROR, MB_RETRYCANCEL, MSG, MessageBoxW, PostQuitMessage, RegisterClassW,
            SW_SHOWNORMAL, SendDlgItemMessageW, SendMessageW, SetDlgItemTextW, SetWindowLongPtrW,
            ShowWindow, TranslateMessage, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_NCCREATE,
            WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_GROUP, WS_MINIMIZEBOX,
            WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
        },
    },
};
use windows_sys::Win32::{Graphics::Gdi::COLOR_BTNFACE, UI::Input::KeyboardAndMouse::EnableWindow};
struct State {
    options: Options,
    uninstall: bool,
    finished: bool,
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
}
pub fn show(options: Options, uninstall: bool) -> u32 {
    let state = core::cell::RefCell::new(State {
        options,
        uninstall,
        finished: false,
        font: unsafe {
            windows_sys::Win32::Graphics::Gdi::CreateFontW(
                -scale(12),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                windows_sys::core::w!("Segoe UI"),
            )
        },
    });
    // SAFETY: The registered class and stack-owned state outlive the message loop.
    unsafe {
        let instance = GetModuleHandleW(core::ptr::null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: windows_sys::core::w!("Voyager7Setup"),
            hCursor: LoadCursorW(core::ptr::null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const class);
        let controls = INITCOMMONCONTROLSEX {
            dwSize: u32::try_from(core::mem::size_of::<INITCOMMONCONTROLSEX>()).unwrap_or(0),
            dwICC: ICC_PROGRESS_CLASS,
        };
        InitCommonControlsEx(&raw const controls);
        let window = CreateWindowExW(
            0,
            class.lpszClassName,
            windows_sys::core::w!("Voyager7 Setup"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(600),
            scale(window_height(uninstall)),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            instance,
            (&raw const state).cast(),
        );
        if window.is_null() {
            return 1;
        }
        ShowWindow(window, SW_SHOWNORMAL);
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
    // SAFETY: The stack-owned RefCell outlives the window. Win32 can reenter
    // this callback; try_borrow prevents overlapping mutable State references.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const core::cell::RefCell<State>;
        if message == WM_DESTROY {
            PostQuitMessage(0);
            return 0;
        }
        if !pointer.is_null() {
            if message == WM_CREATE {
                if let Ok(state) = (*pointer).try_borrow() {
                    layout(window, &state);
                    return 0;
                }
                return -1;
            }
            if message == WM_COMMAND && w >> 16 == 0 {
                match w & 0xffff {
                    1 => {
                        if let Ok(mut state) = (*pointer).try_borrow_mut() {
                            action(window, &mut state);
                        }
                    }
                    2 => {
                        DestroyWindow(window);
                    }
                    40 | 41 => {
                        if let Ok(mut state) = (*pointer).try_borrow_mut() {
                            let scope = if w & 0xffff == 41 {
                                install::Scope::AllUsers
                            } else {
                                install::Scope::CurrentUser
                            };
                            if !state.finished && !state.uninstall && scope != state.options.scope {
                                state.options.scope = scope;
                                let saved = crate::registry::read(
                                    scope,
                                    crate::registry::KEY,
                                    "InstallLocation",
                                );
                                state.options.directory = if saved.is_empty() {
                                    scope.default_directory()
                                } else {
                                    saved
                                };
                                SetDlgItemTextW(
                                    window,
                                    11,
                                    wide(&state.options.directory).as_ptr(),
                                );
                            }
                        }
                    }
                    12 => {
                        browse(window);
                    }
                    _ => {}
                }
                return 0;
            }
        }
        DefWindowProcW(window, message, w, l)
    }
}

fn control(
    window: HWND,
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
    class: &str,
    label: &str,
    style: u32,
    rect: [i32; 4],
    id: u16,
) -> HWND {
    // SAFETY: Parent is live; strings remain alive through the synchronous call.
    unsafe {
        let handle = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            scale(rect[0]),
            scale(rect[1]),
            scale(rect[2]),
            scale(rect[3]),
            window,
            usize::from(id) as _,
            GetModuleHandleW(core::ptr::null()),
            core::ptr::null(),
        );
        SendMessageW(handle, WM_SETFONT, font as usize, 1);
        handle
    }
}
fn layout(window: HWND, state: &State) {
    control(
        window,
        state.font,
        "STATIC",
        if state.uninstall {
            "Remove Voyager7"
        } else {
            "Install Voyager7"
        },
        0,
        [24, 18, 520, 24],
        10,
    );
    control(
        window,
        state.font,
        "EDIT",
        &state.options.directory,
        WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        [24, 54, 430, 26],
        11,
    );
    control(
        window,
        state.font,
        "BUTTON",
        "Browse…",
        WS_TABSTOP,
        [464, 54, 100, 26],
        12,
    );
    scope_controls(window, state);
    choices(window, state);
    console_choice(window, state);
    control(
        window,
        state.font,
        "msctls_progress32",
        "",
        0,
        [24, content_bottom(state), 540, 18],
        30,
    );
    control(
        window,
        state.font,
        "BUTTON",
        if state.uninstall {
            "Uninstall"
        } else {
            "Install"
        },
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [350, content_bottom(state) + 40, 100, 30],
        1,
    );
    control(
        window,
        state.font,
        "BUTTON",
        "Cancel",
        WS_TABSTOP,
        [464, content_bottom(state) + 40, 100, 30],
        2,
    );
}
fn scope_controls(window: HWND, state: &State) {
    if !state.uninstall {
        for (id, label, x, selected) in [
            (
                40,
                "&Just me",
                24,
                state.options.scope == install::Scope::CurrentUser,
            ),
            (
                41,
                "&All users (administrator)",
                200,
                state.options.scope == install::Scope::AllUsers,
            ),
        ] {
            let radio = control(
                window,
                state.font,
                "BUTTON",
                label,
                WS_TABSTOP | BS_AUTORADIOBUTTON as u32 | if id == 40 { WS_GROUP } else { 0 },
                [x, 88, if id == 40 { 160 } else { 340 }, 24],
                id,
            );
            unsafe {
                SendMessageW(radio, BM_SETCHECK, usize::from(selected), 0);
            }
        }
    }
}
fn choices(window: HWND, state: &State) {
    if state.uninstall {
        control(
            window,
            state.font,
            "BUTTON",
            "Also remove settings",
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [24, 100, 520, 24],
            20,
        );
    } else {
        for (index, label) in [
            "Terminal font (Cascadia Mono)",
            "Emoji font (Noto)",
            "Start menu shortcut",
            "Add to PATH",
        ]
        .iter()
        .enumerate()
        {
            let id = 20 + u16::try_from(index).unwrap_or(0);
            let checkbox = control(
                window,
                state.font,
                "BUTTON",
                label,
                WS_TABSTOP | BS_AUTOCHECKBOX as u32 | if index == 0 { WS_GROUP } else { 0 },
                [24, 124 + i32::try_from(index).unwrap_or(0) * 30, 520, 24],
                id,
            );
            unsafe {
                SendMessageW(
                    checkbox,
                    BM_SETCHECK,
                    usize::from(state.options.choices.get(index).copied().unwrap_or(false)),
                    0,
                );
            }
        }
    }
}
fn action(window: HWND, state: &mut State) {
    if state.finished {
        if !state.uninstall && unsafe { SendDlgItemMessageW(window, 25, BM_GETCHECK, 0, 0) } == 1 {
            crate::registry::refresh_process_path();
            util::launch(&format!("{}\\voyager7.exe", state.options.directory));
        }
        unsafe {
            DestroyWindow(window);
        }
        return;
    }
    read_options(window, state);
    unsafe {
        EnableWindow(GetDlgItem(window, 1), 0);
        SendDlgItemMessageW(window, 30, PBM_SETPOS, 10, 0);
    }
    // Retry is explicit; a running terminal is never killed.
    loop {
        match install::execute(&state.options, state.uninstall) {
            Ok(()) => {
                finish(window, state);
                break;
            }
            Err(code) => {
                let message = if code == 1638 {
                    "Voyager7 is installed in the other scope. Uninstall that copy before changing scope.".into()
                } else if code == 1223 {
                    "Administrator approval was cancelled. Retry to request approval again.".into()
                } else if code == 32 {
                    "Close Voyager7, then choose Retry.".into()
                } else {
                    format!("Setup failed (Windows error {code}). Retry or cancel.")
                };
                if unsafe {
                    MessageBoxW(
                        window,
                        wide(&message).as_ptr(),
                        windows_sys::core::w!("Voyager7 Setup"),
                        MB_RETRYCANCEL | MB_ICONERROR,
                    )
                } != IDRETRY
                {
                    break;
                }
            }
        }
    }
    unsafe {
        EnableWindow(GetDlgItem(window, 1), 1);
    }
}
fn console_choice(window: HWND, state: &State) {
    if state.uninstall {
        return;
    }
    if util::modern_console() {
        let checkbox = control(
            window,
            state.font,
            "BUTTON",
            "Modern console host (recommended)",
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [24, 244, 520, 24],
            24,
        );
        unsafe {
            SendMessageW(
                checkbox,
                BM_SETCHECK,
                usize::from(state.options.choices.get(4).copied().unwrap_or(false)),
                0,
            );
        }
    }
}
fn window_height(uninstall: bool) -> i32 {
    if uninstall {
        276
    } else if util::modern_console() {
        410
    } else {
        380
    }
}
fn content_bottom(state: &State) -> i32 {
    if state.uninstall {
        150
    } else if util::modern_console() {
        284
    } else {
        254
    }
}
fn read_options(window: HWND, state: &mut State) {
    let mut buffer = vec![0; 32768];
    let count = unsafe { GetDlgItemTextW(window, 11, buffer.as_mut_ptr(), 32768) };
    state.options.directory =
        alloc::string::String::from_utf16_lossy(buffer.get(..count as usize).unwrap_or(&[]));
    if state.uninstall {
        state.options.settings = unsafe { SendDlgItemMessageW(window, 20, BM_GETCHECK, 0, 0) } == 1;
    } else {
        for (index, choice) in state.options.choices.iter_mut().enumerate() {
            *choice = unsafe {
                SendDlgItemMessageW(
                    window,
                    20 + i32::try_from(index).unwrap_or(0),
                    BM_GETCHECK,
                    0,
                    0,
                )
            } == 1;
        }
    }
}
fn finish(window: HWND, state: &mut State) {
    state.finished = true;
    unsafe {
        SendDlgItemMessageW(window, 30, PBM_SETPOS, 100, 0);
        SetDlgItemTextW(window, 10, windows_sys::core::w!("Finished"));
        SetDlgItemTextW(window, 1, windows_sys::core::w!("Finish"));
        for id in [11, 12, 14, 20, 21, 22, 23, 24, 40, 41] {
            ShowWindow(GetDlgItem(window, id), 0);
        }
        if !state.uninstall {
            control(
                window,
                state.font,
                "BUTTON",
                "Launch Voyager7",
                BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
                [24, 94, 300, 24],
                25,
            );
            SendDlgItemMessageW(window, 25, BM_SETCHECK, 1, 0);
        }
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
                SetDlgItemTextW(window, 11, path.as_ptr());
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

fn scale(value: i32) -> i32 {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, LOGPIXELSX, ReleaseDC};
    // SAFETY: Screen DC is borrowed briefly and released on this thread.
    unsafe {
        let dc = GetDC(core::ptr::null_mut());
        let dpi = GetDeviceCaps(dc, i32::try_from(LOGPIXELSX).unwrap_or(88)).max(96);
        ReleaseDC(core::ptr::null_mut(), dc);
        value * dpi / 96
    }
}

impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: Controls have been destroyed before their owned font is freed.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DeleteObject(self.font);
        }
    }
}

// windows-sys binds these exports to combase.dll, which is absent on Windows 7.
// The historical ole32 exports are available on every supported OS.
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const core::ffi::c_void, flags: u32) -> i32;
    fn CoUninitialize();
}
