//! Per-monitor DPI (ADR 0020). The manifest asks for Per-Monitor V2 on
//! Windows 10 1703+, per-monitor (v1) on 8.1 and system-aware on 7, so
//! Windows never bitmap-stretches Voyager7: everything is drawn at the DPI
//! of the window it belongs to.
//!
//! - A terminal window keeps its DPI in the `V7Dpi` property: set when it is
//!   created and on every `WM_DPICHANGED`. Its child windows and owned popups
//!   (menus, the palette, toasts, the find bar, Settings) take it from there.
//! - Drawing code that has no window at hand reads [`current`]: the DPI of
//!   the window whose message, or whose app-loop turn, is running (the
//!   [`Scope`] that set it), else the system DPI. All UI runs on one thread.
//! - The per-monitor APIs are Windows 8.1 and 10 only, so they are resolved at
//!   run time; Windows 7 has the system DPI everywhere.
//! - `--diag-dpi=N` makes every window start at N while the system DPI stays
//!   what Windows says (a second monitor at another scale), and lets
//!   [`DIAG_CHANGE`] fake a `WM_DPICHANGED`; for tests on one-monitor VMs.
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::core::w;

/// Windows' reference DPI: 100%.
pub(crate) const BASE: u16 = 96;
/// `WM_DPICHANGED`.
pub(crate) const WM_DPICHANGED: u32 = 0x02e0;
/// With `--diag-dpi`: a `WM_DPICHANGED` to the DPI in `wParam`, as a move to a
/// monitor at that scale would send, posted by a test to its own window.
pub(crate) const DIAG_CHANGE: u32 = 0x8060;
const PROPERTY: *const u16 = w!("V7Dpi");

static SYSTEM: AtomicU32 = AtomicU32::new(0);
/// The running scope's DPI; 0 outside every scope.
static AMBIENT: AtomicU32 = AtomicU32::new(0);
/// `--diag-dpi=N`: 0 not read yet, 1 absent, else N.
static OVERRIDE: AtomicU32 = AtomicU32::new(0);

/// A DPI Windows can report, else `None` (a failed or absurd query).
fn valid(dpi: u32) -> Option<u16> {
    u16::try_from(dpi).ok().filter(|d| (48..=960).contains(d))
}

/// The system DPI: the primary monitor's scale at sign-in, which Windows 7
/// uses for every window and later versions for system metrics and fonts
/// (`SPI_GETNONCLIENTMETRICS`). It cannot change while the process runs.
#[must_use]
pub(crate) fn system() -> u16 {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, LOGPIXELSX, ReleaseDC};
    let cached = SYSTEM.load(Ordering::Relaxed);
    if cached != 0 {
        return u16::try_from(cached).unwrap_or(BASE);
    }
    // SAFETY: The desktop DC is released on this thread after the synchronous query.
    let dpi = unsafe {
        let dc = GetDC(core::ptr::null_mut());
        if dc.is_null() {
            return BASE;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX.cast_signed());
        ReleaseDC(core::ptr::null_mut(), dc);
        u32::try_from(dpi).ok().and_then(valid).unwrap_or(BASE)
    };
    SYSTEM.store(u32::from(dpi), Ordering::Relaxed);
    dpi
}

/// `--diag-dpi=N`, read once.
fn diag_override() -> Option<u16> {
    let mut value = OVERRIDE.load(Ordering::Relaxed);
    if value == 0 {
        value = crate::arguments()
            .iter()
            .find_map(|a| a.strip_prefix("--diag-dpi=")?.parse::<u32>().ok())
            .and_then(valid)
            .map_or(1, u32::from);
        OVERRIDE.store(value, Ordering::Relaxed);
    }
    (value != 1).then(|| u16::try_from(value).unwrap_or(BASE))
}

/// Whether `--diag-dpi` is on: then [`DIAG_CHANGE`] is honoured.
#[must_use]
pub(crate) fn diagnostic() -> bool {
    diag_override().is_some()
}

/// A function exported by a system DLL that may predate it, resolved once:
/// 0 not looked up yet, 1 absent.
fn resolve(cache: &AtomicUsize, dll: *const u16, name: &core::ffi::CStr) -> Option<usize> {
    let mut address = cache.load(Ordering::Relaxed);
    if address == 0 {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        // SAFETY: user32 and shcore stay loaded for the process once loaded;
        // the name is NUL-terminated.
        address = unsafe {
            let module = LoadLibraryW(dll);
            if module.is_null() {
                1
            } else {
                GetProcAddress(module, name.as_ptr().cast()).map_or(1, |f| f as usize)
            }
        };
        cache.store(address, Ordering::Relaxed);
    }
    (address != 1).then_some(address)
}

/// `GetDpiForWindow` (Windows 10 1607).
fn dpi_for_window(window: HWND) -> Option<u16> {
    static CACHE: AtomicUsize = AtomicUsize::new(0);
    let address = resolve(&CACHE, w!("user32.dll"), c"GetDpiForWindow")?;
    // SAFETY: The documented signature; the HWND is checked by Windows.
    let dpi = unsafe {
        let call: unsafe extern "system" fn(HWND) -> u32 = core::mem::transmute(address);
        call(window)
    };
    valid(dpi)
}

/// The DPI a window on `monitor` gets: `--diag-dpi`, else the monitor's
/// (Windows 8.1+), else the system's (Windows 7). The quick terminal sizes
/// itself for the monitor it is about to show on (ADR 0021).
#[must_use]
pub(crate) fn for_monitor(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> u16 {
    diag_override()
        .or_else(|| dpi_for_monitor(monitor))
        .unwrap_or_else(system)
}

/// `GetDpiForMonitor(MDT_EFFECTIVE_DPI)` (Windows 8.1, shcore).
fn dpi_for_monitor(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<u16> {
    static CACHE: AtomicUsize = AtomicUsize::new(0);
    if monitor.is_null() {
        return None;
    }
    let address = resolve(&CACHE, w!("shcore.dll"), c"GetDpiForMonitor")?;
    let (mut x, mut y) = (0_u32, 0_u32);
    // SAFETY: The documented signature; both outputs are live locals.
    let result = unsafe {
        let call: unsafe extern "system" fn(
            windows_sys::Win32::Graphics::Gdi::HMONITOR,
            i32,
            *mut u32,
            *mut u32,
        ) -> i32 = core::mem::transmute(address);
        call(monitor, 0, &raw mut x, &raw mut y)
    };
    if result < 0 { None } else { valid(x) }
}

/// The DPI Windows gives `window` (without `--diag-dpi`): its own on Windows
/// 10, its monitor's on 8.1, the system's on 7. Windows draws the window
/// frame and answers system metrics at this DPI.
#[must_use]
pub(crate) fn native(window: HWND) -> u16 {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    if let Some(dpi) = dpi_for_window(window) {
        return dpi;
    }
    // SAFETY: A scalar query; a stale HWND gives the nearest monitor or null.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    dpi_for_monitor(monitor).unwrap_or_else(system)
}

/// Give a new terminal window its DPI: `--diag-dpi`, else Windows'.
pub(crate) fn init(window: HWND) -> u16 {
    let dpi = diag_override().unwrap_or_else(|| native(window));
    set(window, dpi);
    dpi
}

/// Record `window`'s DPI (from `WM_DPICHANGED`); its children and owned
/// popups follow.
pub(crate) fn set(window: HWND, dpi: u16) {
    // SAFETY: A scalar property on a live window of this thread; removed by
    // Windows with the window.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetPropW(
            window,
            PROPERTY,
            usize::from(dpi) as _,
        );
    }
}

/// An owned top-level window (Settings, the Inspector) keeps the DPI its
/// owner had when it opened, until its own `WM_DPICHANGED`.
pub(crate) fn adopt(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow};
    // SAFETY: A scalar query on a live window.
    let owner = unsafe { GetWindow(window, GW_OWNER) };
    let dpi = if owner.is_null() {
        diag_override().unwrap_or_else(|| native(window))
    } else {
        of(owner)
    };
    set(window, dpi);
}

/// A new owned window records the DPI it is being made at ([`current`]):
/// its creator's, or the one a re-creation after `WM_DPICHANGED` asks for.
pub(crate) fn record_current(window: HWND) {
    set(window, current());
}

/// The DPI `window` is drawn at: its own recorded DPI, else its top-level
/// window's, else its owner's (a popup's terminal window), else Windows'.
#[must_use]
pub(crate) fn of(window: HWND) -> u16 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GW_OWNER, GetAncestor, GetPropW, GetWindow,
    };
    if window.is_null() {
        return current();
    }
    // SAFETY: Scalar property and ancestry queries on this thread's windows.
    unsafe {
        let own = GetPropW(window, PROPERTY) as usize;
        if let Some(dpi) = u32::try_from(own).ok().and_then(valid) {
            return dpi;
        }
        let root = GetAncestor(window, GA_ROOT);
        let mut next = if root.is_null() { window } else { root };
        for _ in 0..8 {
            let recorded = GetPropW(next, PROPERTY) as usize;
            if let Some(dpi) = u32::try_from(recorded).ok().and_then(valid) {
                return dpi;
            }
            let owner = GetWindow(next, GW_OWNER);
            if owner.is_null() {
                break;
            }
            next = owner;
        }
        diag_override().unwrap_or_else(|| native(if root.is_null() { window } else { root }))
    }
}

/// The DPI drawing code without a window uses: the running [`Scope`]'s,
/// else the system DPI.
#[must_use]
pub(crate) fn current() -> u16 {
    u16::try_from(AMBIENT.load(Ordering::Relaxed))
        .ok()
        .and_then(|d| valid(u32::from(d)))
        .unwrap_or_else(system)
}

/// While alive, [`current`] is a window's DPI; the previous one comes back
/// when it drops, so nested messages for other windows nest cleanly.
#[derive(Debug)]
#[must_use]
pub struct Scope(u32);
impl Scope {
    /// [`current`] becomes `window`'s DPI ([`of`]).
    pub(crate) fn enter(window: HWND) -> Self {
        Self::at(of(window))
    }
    /// [`current`] becomes `dpi`.
    pub fn at(dpi: u16) -> Self {
        Self(AMBIENT.swap(u32::from(dpi), Ordering::Relaxed))
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        AMBIENT.store(self.0, Ordering::Relaxed);
    }
}

/// A size Windows gave at the system DPI (a `SPI_GETNONCLIENTMETRICS` font
/// height, a system metric before Windows 10), at [`current`].
#[must_use]
pub(crate) fn from_system(value: i32) -> i32 {
    v7_core::dpi::rescale(value, system(), current())
}

/// `GetSystemMetricsForDpi` (Windows 10 1607) at `window`'s DPI as Windows
/// sees it ([`native`]), since these size the frame Windows draws; plain
/// `GetSystemMetrics` (the system DPI) before.
#[must_use]
pub(crate) fn metric(
    window: HWND,
    index: windows_sys::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX,
) -> i32 {
    static CACHE: AtomicUsize = AtomicUsize::new(0);
    if let Some(address) = resolve(&CACHE, w!("user32.dll"), c"GetSystemMetricsForDpi") {
        // SAFETY: The documented signature with scalar arguments.
        return unsafe {
            let call: unsafe extern "system" fn(i32, u32) -> i32 = core::mem::transmute(address);
            call(index, u32::from(native(window)))
        };
    }
    // SAFETY: A scalar query.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(index) }
}

/// `AdjustWindowRectExForDpi` (Windows 10 1607) at `window`'s native DPI,
/// else `AdjustWindowRectEx`. False on failure.
pub(crate) fn adjust_rect(window: HWND, rect: &mut RECT, style: u32, extended: u32) -> bool {
    static CACHE: AtomicUsize = AtomicUsize::new(0);
    if let Some(address) = resolve(&CACHE, w!("user32.dll"), c"AdjustWindowRectExForDpi") {
        // SAFETY: The documented signature; the RECT is a live exclusive borrow.
        return unsafe {
            let call: unsafe extern "system" fn(*mut RECT, u32, i32, u32, u32) -> i32 =
                core::mem::transmute(address);
            call(rect, style, 0, extended, u32::from(native(window))) != 0
        };
    }
    // SAFETY: The RECT is a live exclusive borrow.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx(rect, style, 0, extended)
            != 0
    }
}

/// `EnableNonClientDpiScaling` in `WM_NCCREATE`: Windows 10 1607 scales the
/// frame of a per-monitor (v1) window, which 1703+ (v2) does by itself.
pub(crate) fn non_client_scaling(window: HWND) {
    static CACHE: AtomicUsize = AtomicUsize::new(0);
    if let Some(address) = resolve(&CACHE, w!("user32.dll"), c"EnableNonClientDpiScaling") {
        // SAFETY: The documented signature, called from WM_NCCREATE.
        unsafe {
            let call: unsafe extern "system" fn(HWND) -> i32 = core::mem::transmute(address);
            call(window);
        }
    }
}

/// How this process is DPI aware, for `+version --full`.
#[must_use]
pub(crate) fn awareness() -> &'static str {
    static EQUAL: AtomicUsize = AtomicUsize::new(0);
    static PROCESS_CONTEXT: AtomicUsize = AtomicUsize::new(0);
    static CONTEXT: AtomicUsize = AtomicUsize::new(0);
    static FROM_CONTEXT: AtomicUsize = AtomicUsize::new(0);
    static PROCESS: AtomicUsize = AtomicUsize::new(0);
    static AWARE: AtomicUsize = AtomicUsize::new(0);
    // SAFETY: Documented signatures; the outputs are live locals.
    unsafe {
        if let Some(get) = resolve(&CONTEXT, w!("user32.dll"), c"GetThreadDpiAwarenessContext")
            && let Some(from) = resolve(
                &FROM_CONTEXT,
                w!("user32.dll"),
                c"GetAwarenessFromDpiAwarenessContext",
            )
        {
            let get: unsafe extern "system" fn() -> isize = core::mem::transmute(get);
            let from: unsafe extern "system" fn(isize) -> i32 = core::mem::transmute(from);
            // The process's context (Windows 10 1803), else this thread's.
            let context = match resolve(
                &PROCESS_CONTEXT,
                w!("user32.dll"),
                c"GetDpiAwarenessContextForProcess",
            ) {
                Some(of) => {
                    let of: unsafe extern "system" fn(isize) -> isize = core::mem::transmute(of);
                    of(-1)
                }
                None => get(),
            };
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 is -4.
            if let Some(equal) = resolve(&EQUAL, w!("user32.dll"), c"AreDpiAwarenessContextsEqual")
            {
                let equal: unsafe extern "system" fn(isize, isize) -> i32 =
                    core::mem::transmute(equal);
                if equal(context, -4) != 0 {
                    return "per-monitor v2";
                }
            }
            return match from(context) {
                2 => "per-monitor aware",
                1 => "system aware",
                0 => "unaware",
                _ => "unknown",
            };
        }
        if let Some(process) = resolve(&PROCESS, w!("shcore.dll"), c"GetProcessDpiAwareness") {
            let process: unsafe extern "system" fn(isize, *mut i32) -> i32 =
                core::mem::transmute(process);
            let mut value = -1;
            if process(0, &raw mut value) >= 0 {
                return match value {
                    2 => "per-monitor aware",
                    1 => "system aware",
                    0 => "unaware",
                    _ => "unknown",
                };
            }
        }
        if let Some(aware) = resolve(&AWARE, w!("user32.dll"), c"IsProcessDPIAware") {
            let aware: unsafe extern "system" fn() -> i32 = core::mem::transmute(aware);
            return if aware() != 0 {
                "system aware"
            } else {
                "unaware"
            };
        }
    }
    "unknown"
}

/// Each monitor's effective DPI, in Windows' order (up to 8), for
/// `+version --full`.
#[must_use]
pub(crate) fn monitors() -> alloc::vec::Vec<u16> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
        // SAFETY: `data` is the live Vec below, for this synchronous enumeration.
        let list = unsafe { &mut *(data as *mut alloc::vec::Vec<u16>) };
        list.push(dpi_for_monitor(monitor).unwrap_or_else(system));
        i32::from(list.len() < 8)
    }
    let mut list = alloc::vec::Vec::new();
    // SAFETY: The callback only runs during this call, with the live list.
    unsafe {
        EnumDisplayMonitors(
            core::ptr::null_mut(),
            core::ptr::null(),
            Some(each),
            (&raw mut list) as LPARAM,
        );
    }
    list
}

/// With `--diag-dpi`, the `WM_DPICHANGED` a move to a monitor at `dpi` would
/// send `window`: its rectangle scaled from its top-left corner.
pub(crate) fn fake_change(window: HWND, dpi: u16) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, SendMessageW};
    let Some(dpi) = valid(u32::from(dpi)) else {
        return;
    };
    let old = of(window);
    let mut rect = RECT::default();
    // SAFETY: A query and a synchronous message to our own live window; the
    // RECT outlives the call.
    unsafe {
        if GetWindowRect(window, &raw mut rect) == 0 {
            return;
        }
        let suggested =
            v7_core::dpi::suggested([rect.left, rect.top, rect.right, rect.bottom], old, dpi);
        let rect = RECT {
            left: suggested[0],
            top: suggested[1],
            right: suggested[2],
            bottom: suggested[3],
        };
        let word = usize::from(dpi) | (usize::from(dpi) << 16);
        SendMessageW(window, WM_DPICHANGED, word, (&raw const rect) as isize);
    }
}
