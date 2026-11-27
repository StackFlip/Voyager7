//! One taskbar thumbnail per tab (`v7-taskbar-tabs`), written from the
//! Windows 7 taskbar documentation (`ITaskbarList3::RegisterTab` and the DWM
//! iconic thumbnail functions). `ConEmu` is prior art only.
//!
//! Each tab is stood for by a hidden proxy window that never shows. The
//! taskbar lists the proxies in the window's group, in tab order, titled with
//! their window text. Windows asks a proxy for a thumbnail
//! (`WM_DWMSENDICONICTHUMBNAIL`) or for the window as it would look with that
//! tab shown (`WM_DWMSENDICONICLIVEPREVIEWBITMAP`) when it holds none; the
//! proxy records the request and wakes the main window, whose loop draws the
//! tab and hands the bitmap back. Windows 10 sizes a thumbnail's slot from
//! the bitmap it holds when the thumbnail pops up and stretches a bitmap that
//! arrives later, so the proxy also asks for its own thumbnail when it is
//! created and whenever its bitmap went stale, within the box Windows last
//! asked for or, before that, the largest bitmap DWM takes. Clicking a
//! thumbnail activates its proxy, which switches the main window to the tab;
//! its close button closes the tab. `v7_core::taskbar_tabs` decides every
//! taskbar call.
//!
//! A window with a single tab has no proxy: its button is Windows' own, with
//! the whole-window thumbnail and peek. The proxies are registered with the
//! second tab and all unregistered when one tab is left.
//!
//! Thumbnails need the desktop compositor. Without it (Windows 7 Basic or
//! Classic) no proxy exists and the window keeps its single button; the
//! window re-checks on `WM_DWMCOMPOSITIONCHANGED`. DWM is bound at run time.
use alloc::{boxed::Box, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr,
};
use v7_core::taskbar_tabs::{Op, Registry, Tab};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
        UI::WindowsAndMessaging::{
            CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
            GetWindowLongPtrW, IsIconic, PostMessageW, SW_RESTORE, SetForegroundWindow,
            SetWindowLongPtrW, ShowWindow, WM_NCCREATE, WM_NCDESTROY, WNDCLASSW,
        },
    },
    w,
};

/// Posted to the main window: a proxy wants a bitmap.
pub(crate) const WM_ICONIC: u32 = 0x8060;
/// Posted to the main window: wParam a tab id, lParam `ACTIVATE` or `CLOSE`.
pub(crate) const WM_PROXY: u32 = 0x8061;
pub(crate) const ACTIVATE: isize = 1;
pub(crate) const CLOSE: isize = 2;
/// Wakes the loop when a changed thumbnail may be refreshed.
pub(crate) const REFRESH_TIMER: usize = 0x5760;
/// Lets the application free its offscreen renderer once nobody looks.
pub(crate) const IDLE_TIMER: usize = 0x5761;
const IDLE_MS: u32 = 10_000;

const WM_DWMSENDICONICTHUMBNAIL: u32 = 0x0323;
const WM_DWMSENDICONICLIVEPREVIEWBITMAP: u32 = 0x0326;
const DWMWA_FORCE_ICONIC_REPRESENTATION: u32 = 7;
const DWMWA_HAS_ICONIC_BITMAP: u32 = 10;
const DWM_SIT_DISPLAYFRAME: u32 = 1;
/// The active tab's preview is the real window (`ITaskbarList4`).
const STPF_USEAPPPEEKWHENACTIVE: u32 = 8;

/// What Windows asked a tab's proxy for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Iconic {
    /// A thumbnail at most this wide and high.
    Thumbnail(u32, u32),
    /// The window as it would look with the tab shown (Aero Peek).
    Preview,
}

/// State a proxy's window procedure reads; boxed so its address outlives
/// the proxy window.
#[derive(Debug)]
struct Proxy {
    main: HWND,
    id: u64,
    thumbnail: Cell<Option<(u32, u32)>>,
    preview: Cell<bool>,
}

#[derive(Debug)]
pub(crate) struct Tabs {
    registry: RefCell<Registry>,
    proxies: RefCell<Vec<(Box<Proxy>, HWND)>>,
    /// Cached `DwmIsCompositionEnabled`; None after a change.
    composition: Cell<Option<bool>>,
    /// The refresh timer is set.
    timer: Cell<bool>,
    /// The thumbnail box Windows asks for (or takes), once known.
    limit: Cell<Option<(u32, u32)>>,
    /// `--diag-taskbar-tabs`: register without composition (Basic theme
    /// lists the proxies by title), to check registration and clicks.
    force: bool,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            registry: RefCell::default(),
            proxies: RefCell::default(),
            composition: Cell::new(None),
            timer: Cell::new(false),
            limit: Cell::new(None),
            force: crate::arguments()
                .iter()
                .any(|a| a == "--diag-taskbar-tabs"),
        }
    }
}

impl Tabs {
    /// Bring the taskbar to `tabs` with `active` selected. `option` is
    /// `v7-taskbar-tabs`; without composition, or with a single tab, every
    /// proxy goes away. True when the last proxy went and the window's own
    /// button is back, which then needs its progress again.
    pub(crate) fn sync(
        &self,
        main: HWND,
        option: bool,
        tabs: &[Tab<'_>],
        active: Option<u64>,
    ) -> bool {
        let on = v7_core::taskbar_tabs::enabled(option, self.force || self.composed());
        if !v7_core::taskbar_tabs::grouped(on, tabs.len()) && self.registry.borrow().is_empty() {
            return false;
        }
        let ops = self.registry.borrow_mut().sync(on, tabs, active);
        let mut restored = false;
        for op in ops {
            restored |= op == Op::Restore;
            self.apply(main, op);
        }
        self.refresh(main);
        restored
    }
    /// Whether `sync` has anything to do: thumbnails can show, or proxies
    /// remain to be removed. False on Windows 7 Basic and Classic.
    pub(crate) fn wanted(&self, option: bool) -> bool {
        v7_core::taskbar_tabs::enabled(option, self.force || self.composed())
            || !self.registry.borrow().is_empty()
    }
    /// The taskbar (re)created the window's button: Explorer restarted, or
    /// the button appeared after the first registration. Register the same
    /// proxies again; nothing is destroyed, so this cannot repeat itself.
    pub(crate) fn taskbar_created(&self, main: HWND) {
        let ops = self.registry.borrow().replay();
        for op in ops {
            self.apply(main, op);
        }
    }
    /// The compositor turned on or off.
    pub(crate) fn composition_changed(&self) {
        self.composition.set(None);
    }
    fn composed(&self) -> bool {
        if let Some(on) = self.composition.get() {
            return on;
        }
        let on = composition();
        self.composition.set(Some(on));
        on
    }
    fn proxy(&self, id: u64) -> Option<HWND> {
        self.proxies
            .borrow()
            .iter()
            .find(|(p, _)| p.id == id)
            .map(|(_, h)| *h)
    }
    /// A hidden proxy window for tab `id`, registered with the taskbar.
    fn create(&self, main: HWND, id: u64) {
        let proxy = Box::new(Proxy {
            main,
            id,
            thumbnail: Cell::new(None),
            preview: Cell::new(false),
        });
        let window = create(&proxy);
        if window.is_null() {
            return;
        }
        // An elevated Voyager7 still hears the taskbar and DWM.
        for message in [
            WM_DWMSENDICONICTHUMBNAIL,
            WM_DWMSENDICONICLIVEPREVIEWBITMAP,
            0x0010,
            0x0112,
        ] {
            allow(window, message);
        }
        set_attribute(window, DWMWA_FORCE_ICONIC_REPRESENTATION);
        set_attribute(window, DWMWA_HAS_ICONIC_BITMAP);
        self.proxies.borrow_mut().push((proxy, window));
        self.apply(main, Op::Register(id));
        self.push(main, id);
    }
    /// Draw the tab's thumbnail before anyone looks, so Windows never pops
    /// up a thumbnail without one.
    fn push(&self, main: HWND, id: u64) {
        let proxies = self.proxies.borrow();
        let Some((proxy, window)) = proxies.iter().find(|(p, _)| p.id == id) else {
            return;
        };
        let Some(limit) = self.limit.get().or_else(|| probe(*window)) else {
            return;
        };
        self.limit.set(Some(limit));
        proxy.thumbnail.set(Some(limit));
        // SAFETY: The main window is live; a posted message only wakes it.
        unsafe {
            PostMessageW(main, WM_ICONIC, 0, 0);
        }
    }
    fn apply(&self, main: HWND, op: Op) {
        match op {
            Op::Create(id) => self.create(main, id),
            Op::Register(id) => {
                if let Some(window) = self.proxy(id) {
                    crate::taskbar::register_tab(window, main);
                    crate::taskbar::tab_properties(window, STPF_USEAPPPEEKWHENACTIVE);
                }
            }
            Op::Destroy(id) => {
                let mut proxies = self.proxies.borrow_mut();
                if let Some(at) = proxies.iter().position(|(p, _)| p.id == id) {
                    let (proxy, window) = proxies.remove(at);
                    drop(proxies);
                    destroy(window);
                    drop(proxy);
                }
            }
            Op::Order(id, before) => {
                if let Some(window) = self.proxy(id) {
                    let before = before
                        .and_then(|b| self.proxy(b))
                        .unwrap_or(ptr::null_mut());
                    crate::taskbar::order_tab(window, before);
                }
            }
            Op::Activate(id) => {
                if let Some(window) = self.proxy(id) {
                    crate::taskbar::activate_tab(window, main);
                }
            }
            Op::Title(id, title) => {
                if let Some(window) = self.proxy(id) {
                    let title =
                        v7_core::surface_title::window_title(&title, crate::elevation::shield());
                    let text = crate::look::wide(&title);
                    // SAFETY: The proxy is live on this thread; the text is terminated.
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                            window,
                            text.as_ptr(),
                        );
                    }
                }
            }
            Op::Progress(id, flags, value) => {
                if let Some(window) = self.proxy(id) {
                    crate::taskbar::set(window, flags, value.min(100));
                }
            }
            // The window re-sends its own progress (`Window::taskbar_tabs`).
            Op::Restore => {}
        }
    }
    /// Replace stale bitmaps Windows holds; wake up later for one that
    /// changed too soon after its last bitmap.
    pub(crate) fn refresh(&self, main: HWND) {
        let (stale, later) = self
            .registry
            .borrow_mut()
            .invalidations(crate::fonts::milliseconds());
        for id in stale {
            if let Some(window) = self.proxy(id) {
                // Drops the live preview too, which Windows asks for again.
                invalidate(window);
                self.push(main, id);
            }
        }
        // SAFETY: The timer belongs to the live main window; destruction cancels it.
        unsafe {
            if let Some(due) = later {
                let delay = due.saturating_sub(crate::fonts::milliseconds()).max(10);
                windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(
                    main,
                    REFRESH_TIMER,
                    u32::try_from(delay).unwrap_or(u32::MAX),
                    None,
                );
                self.timer.set(true);
            } else if self.timer.replace(false) {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(main, REFRESH_TIMER);
            }
        }
    }
    pub(crate) fn dirty(&self, id: u64) {
        if let Ok(mut registry) = self.registry.try_borrow_mut() {
            registry.dirty(id);
        }
    }
    pub(crate) fn all_dirty(&self) {
        if let Ok(mut registry) = self.registry.try_borrow_mut() {
            registry.all_dirty();
        }
    }
    /// Take every pending request, in taskbar order.
    pub(crate) fn requests(&self) -> Vec<(u64, Iconic)> {
        let mut requests = Vec::new();
        for (proxy, _) in self.proxies.borrow().iter() {
            if let Some((width, height)) = proxy.thumbnail.take() {
                self.limit.set(Some((width, height)));
                requests.push((proxy.id, Iconic::Thumbnail(width, height)));
            }
            if proxy.preview.replace(false) {
                requests.push((proxy.id, Iconic::Preview));
            }
        }
        requests
    }
    /// The tab position a proxy command refers to.
    pub(crate) fn index(&self, id: u64) -> Option<usize> {
        self.registry.borrow().index(id)
    }
    /// Hand Windows a thumbnail: tightly packed top-down BGRA of `size`.
    pub(crate) fn thumbnail(&self, id: u64, pixels: &[u8], size: (u32, u32)) {
        let Some(window) = self.proxy(id) else {
            return;
        };
        let Some(bitmap) = Dib::new(size) else {
            return;
        };
        bitmap.copy(0, pixels);
        let Some(set) = dwm(c"DwmSetIconicThumbnail") else {
            return;
        };
        // SAFETY: Documented dwmapi export; DWM copies the bitmap.
        let result = unsafe {
            let set: unsafe extern "system" fn(HWND, *mut c_void, u32) -> i32 =
                core::mem::transmute(set);
            set(window, bitmap.handle, 0)
        };
        if result >= 0 {
            self.registry
                .borrow_mut()
                .provided(id, crate::fonts::milliseconds());
        }
    }
    /// Hand Windows the live preview: the main window's client area with the
    /// tab's terminal (`pixels`, `size`) below the rows above it (`top`).
    pub(crate) fn preview(&self, main: HWND, top: u32, id: u64, pixels: &[u8], size: (u32, u32)) {
        let Some(window) = self.proxy(id) else {
            return;
        };
        let Some(height) = size.1.checked_add(top) else {
            return;
        };
        let Some(bitmap) = Dib::new((size.0, height)) else {
            return;
        };
        bitmap.strip(main, top);
        bitmap.copy(top, pixels);
        let (origin, framed) = client_origin(main);
        let Some(set) = dwm(c"DwmSetIconicLivePreviewBitmap") else {
            return;
        };
        // SAFETY: Documented dwmapi export; DWM copies the bitmap.
        let result = unsafe {
            let set: unsafe extern "system" fn(HWND, *mut c_void, *const POINT, u32) -> i32 =
                core::mem::transmute(set);
            set(
                window,
                bitmap.handle,
                &raw const origin,
                if framed { DWM_SIT_DISPLAYFRAME } else { 0 },
            )
        };
        if result >= 0 {
            self.registry
                .borrow_mut()
                .provided(id, crate::fonts::milliseconds());
        }
    }
    /// Unregister and destroy every proxy (the window is closing).
    pub(crate) fn clear(&self) {
        let proxies = core::mem::take(&mut *self.proxies.borrow_mut());
        for (proxy, window) in proxies {
            destroy(window);
            drop(proxy);
        }
        *self.registry.borrow_mut() = Registry::default();
    }
}

impl Drop for Tabs {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Start or restart the countdown after which the offscreen renderer goes.
pub(crate) fn idle_timer(main: HWND) {
    // SAFETY: The timer belongs to the live main window; destruction cancels it.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(main, IDLE_TIMER, IDLE_MS, None);
    }
}

fn create(proxy: &Proxy) -> HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU,
    };
    // SAFETY: Static class strings and a callback with the Win32 ABI; the
    // boxed proxy state outlives the window (`destroy` runs first).
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(proxy_proc),
            hInstance: instance,
            lpszClassName: w!("Voyager7TabProxy"),
            ..core::mem::zeroed()
        };
        if crate::look::register(&class) == 0
            && windows_sys::Win32::Foundation::GetLastError() != 1410
        {
            return ptr::null_mut();
        }
        // Never shown: the taskbar shows it through RegisterTab only.
        CreateWindowExW(
            0,
            class.lpszClassName,
            w!(""),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            -32000,
            -32000,
            160,
            100,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::from_ref(proxy).cast(),
        )
    }
}

fn destroy(window: HWND) {
    crate::taskbar::unregister_tab(window);
    // SAFETY: This thread created the proxy; its state is dropped after.
    unsafe {
        DestroyWindow(window);
    }
}

unsafe extern "system" fn proxy_proc(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 passes a valid window and arguments; the user data is the
    // boxed Proxy, which outlives the window.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(long as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Proxy;
        let Some(proxy) = data.as_ref() else {
            return DefWindowProcW(window, message, word, long);
        };
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            return DefWindowProcW(window, message, word, long);
        }
        let tab = usize::try_from(proxy.id).unwrap_or(usize::MAX);
        match message {
            // A thumbnail was clicked: show the window on that tab.
            0x0006 if word & 0xffff != 0 => {
                if IsIconic(proxy.main) != 0 {
                    ShowWindow(proxy.main, SW_RESTORE);
                }
                SetForegroundWindow(proxy.main);
                PostMessageW(proxy.main, WM_PROXY, tab, ACTIVATE);
                0
            }
            // The thumbnail's close button, or its menu's Close.
            0x0010 => {
                PostMessageW(proxy.main, WM_PROXY, tab, CLOSE);
                0
            }
            0x0112 => {
                match word & 0xfff0 {
                    0xf060 => {
                        PostMessageW(proxy.main, WM_PROXY, tab, CLOSE);
                    }
                    // Minimize, maximize and restore from the thumbnail's menu.
                    command @ (0xf020 | 0xf030 | 0xf120) => {
                        if command != 0xf020 {
                            PostMessageW(proxy.main, WM_PROXY, tab, ACTIVATE);
                        }
                        PostMessageW(proxy.main, 0x0112, command, 0);
                    }
                    _ => {}
                }
                0
            }
            WM_DWMSENDICONICTHUMBNAIL => {
                let width = u32::try_from((long >> 16) & 0xffff).unwrap_or(0);
                let height = u32::try_from(long & 0xffff).unwrap_or(0);
                proxy.thumbnail.set(Some((width, height)));
                PostMessageW(proxy.main, WM_ICONIC, 0, 0);
                0
            }
            WM_DWMSENDICONICLIVEPREVIEWBITMAP => {
                proxy.preview.set(true);
                PostMessageW(proxy.main, WM_ICONIC, 0, 0);
                0
            }
            _ => DefWindowProcW(window, message, word, long),
        }
    }
}

/// A top-down 32-bit DIB section, deleted on drop.
struct Dib {
    handle: *mut c_void,
    bits: *mut u8,
    size: (u32, u32),
}
impl Dib {
    fn new(size: (u32, u32)) -> Option<Self> {
        use windows_sys::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS,
        };
        if size.0 == 0 || size.1 == 0 || size.0 > 8192 || size.1 > 8192 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(core::mem::size_of::<BITMAPINFOHEADER>()).ok()?,
                biWidth: i32::try_from(size.0).ok()?,
                biHeight: -i32::try_from(size.1).ok()?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let mut bits = ptr::null_mut();
        // SAFETY: The header describes a valid top-down 32-bit DIB; Windows
        // allocates the bits, which live until DeleteObject.
        let handle = unsafe {
            CreateDIBSection(
                ptr::null_mut(),
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                ptr::null_mut(),
                0,
            )
        };
        (!handle.is_null() && !bits.is_null()).then_some(Self {
            handle,
            bits: bits.cast(),
            size,
        })
    }
    /// Copy whole rows of packed BGRA from row `top` on, opaque.
    fn copy(&self, top: u32, pixels: &[u8]) {
        let stride = self.size.0 as usize * 4;
        let rows = self.size.1.saturating_sub(top) as usize;
        let start = top as usize * stride;
        let count = (rows * stride).min(pixels.len() / 4 * 4);
        // SAFETY: The DIB holds width * height pixels; the range stays inside.
        let dest = unsafe { core::slice::from_raw_parts_mut(self.bits.add(start), count) };
        for (out, pixel) in dest.chunks_exact_mut(4).zip(pixels.chunks_exact(4)) {
            out.copy_from_slice(pixel);
            if let Some(alpha) = out.get_mut(3) {
                *alpha = u8::MAX;
            }
        }
    }
    /// The main window's rows above the terminal (the tab strip), as shown.
    fn strip(&self, main: HWND, top: u32) {
        use windows_sys::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleDC, DeleteDC, GetDC, ReleaseDC, SRCCOPY, SelectObject,
        };
        if top == 0 {
            return;
        }
        // SAFETY: Both DCs are released; the DIB is selected out before deletion.
        unsafe {
            let source = GetDC(main);
            if source.is_null() {
                return;
            }
            let memory = CreateCompatibleDC(source);
            if !memory.is_null() {
                let old = SelectObject(memory, self.handle);
                BitBlt(
                    memory,
                    0,
                    0,
                    i32::try_from(self.size.0).unwrap_or(0),
                    i32::try_from(top).unwrap_or(0),
                    source,
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(memory, old);
                DeleteDC(memory);
            }
            ReleaseDC(main, source);
        }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: The section is not selected into any DC.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DeleteObject(self.handle);
        }
    }
}

/// The client area's offset from the window's outer corner, and whether
/// Windows should draw a standard frame around the preview (a native
/// caption; the Windows 10 caption and the Aero custom frame are part of
/// the client area).
fn client_origin(main: HWND) -> (POINT, bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, GetWindowRect,
    };
    let framed = crate::caption::legacy() && !crate::aero7::on(main);
    let mut origin = POINT::default();
    // SAFETY: Read-only geometry queries on the live main window.
    unsafe {
        if IsIconic(main) == 0 {
            let mut outer = RECT::default();
            GetWindowRect(main, &raw mut outer);
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(main, &raw mut origin);
            return (
                POINT {
                    x: origin.x - outer.left,
                    y: origin.y - outer.top,
                },
                framed,
            );
        }
        // Minimized: the frame a restored window has.
        let mut frame = RECT::default();
        AdjustWindowRectEx(
            &raw mut frame,
            GetWindowLongW(main, GWL_STYLE).cast_unsigned(),
            0,
            GetWindowLongW(main, GWL_EXSTYLE).cast_unsigned(),
        );
        (
            POINT {
                x: -frame.left,
                y: -frame.top,
            },
            framed,
        )
    }
}

/// A dwmapi export, or None where DWM is missing.
fn dwm(name: &core::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: dwmapi stays loaded once loaded; the name is terminated.
    unsafe {
        let library = LoadLibraryW(w!("dwmapi.dll"));
        if library.is_null() {
            return None;
        }
        GetProcAddress(library, name.as_ptr().cast())
    }
}

/// Desktop composition is on (always from Windows 8).
fn composition() -> bool {
    let Some(query) = dwm(c"DwmIsCompositionEnabled") else {
        return false;
    };
    let mut enabled = 0_i32;
    // SAFETY: Documented signature; scalar output.
    unsafe {
        let query: unsafe extern "system" fn(*mut i32) -> i32 = core::mem::transmute(query);
        query(&raw mut enabled) >= 0 && enabled != 0
    }
}

/// Let `message` through to `window` from a less privileged process.
pub(crate) fn allow(window: HWND, message: u32) {
    // SAFETY: Documented Windows 7 export; no filter-status output.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::ChangeWindowMessageFilterEx(
            window,
            message,
            windows_sys::Win32::UI::WindowsAndMessaging::MSGFLT_ALLOW,
            ptr::null_mut(),
        );
    }
}

/// The registered `TaskbarButtonCreated` message.
pub(crate) fn taskbar_created_message() -> u32 {
    use core::sync::atomic::{AtomicU32, Ordering};
    static MESSAGE: AtomicU32 = AtomicU32::new(0);
    let mut message = MESSAGE.load(Ordering::Relaxed);
    if message == 0 {
        // SAFETY: A terminated static string.
        message = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(w!(
                "TaskbarButtonCreated"
            ))
        };
        MESSAGE.store(message, Ordering::Relaxed);
    }
    message
}

fn set_attribute(window: HWND, attribute: u32) {
    let Some(set) = dwm(c"DwmSetWindowAttribute") else {
        return;
    };
    let on = 1_i32;
    // SAFETY: Documented signature; a BOOL attribute value.
    unsafe {
        let set: unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32 =
            core::mem::transmute(set);
        set(window, attribute, (&raw const on).cast(), 4);
    }
}

/// The largest thumbnail DWM takes for `window`, which is the box it would
/// ask for: it refuses a larger bitmap. None without the compositor. The
/// window is left holding a blank bitmap, replaced when the tab is drawn.
fn probe(window: HWND) -> Option<(u32, u32)> {
    let set = dwm(c"DwmSetIconicThumbnail")?;
    // SAFETY: Documented dwmapi export; DWM copies the bitmap.
    let set: unsafe extern "system" fn(HWND, *mut c_void, u32) -> i32 =
        unsafe { core::mem::transmute(set) };
    // SAFETY: As above, with a live bitmap.
    let fits = |size| Dib::new(size).is_some_and(|b| unsafe { set(window, b.handle, 0) } >= 0);
    let width = v7_core::taskbar_tabs::largest(4096, |w| fits((w, 1)));
    let height = v7_core::taskbar_tabs::largest(4096, |h| fits((1, h)));
    (width > 0 && height > 0).then_some((width, height))
}

fn invalidate(window: HWND) {
    let Some(call) = dwm(c"DwmInvalidateIconicBitmaps") else {
        return;
    };
    // SAFETY: Documented signature.
    unsafe {
        let call: unsafe extern "system" fn(HWND) -> i32 = core::mem::transmute(call);
        call(window);
    }
}
