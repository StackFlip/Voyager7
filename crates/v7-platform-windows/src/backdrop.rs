//! `background-opacity` and `background-blur`: the window composes its
//! client's alpha over what is behind it.
//!
//! - The whole client becomes DWM frame ("sheet of glass",
//!   `DwmExtendFrameIntoClientArea` with -1 margins), so DWM takes the
//!   alpha the renderer presents. `caption::frame` and `glass::refresh` keep
//!   these margins while the window is see-through (`active`).
//! - Windows 10 and later blur behind it with the accent policy
//!   (`SetWindowCompositionAttribute`, `ACCENT_ENABLE_BLURBEHIND`), which
//!   Windows Terminal's earlier releases and Explorer use; it is resolved at
//!   run time and skipped where missing.
//! - Windows 7 with Aero blurs any glass; without `background-blur` the
//!   client instead goes through `DwmEnableBlurBehindWindow` with an empty
//!   region, which is see-through without the blur.
//! - Without desktop composition (Windows 7 Basic or Classic) nothing
//!   composes alpha: the window stays opaque.
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetPropW, RemovePropW, SetPropW};
use windows_sys::core::w;

/// Whether `window` is see-through now.
pub(crate) fn active(window: HWND) -> bool {
    // SAFETY: Read-only scalar property on a live HWND.
    unsafe { !GetPropW(window, w!("V7Translucent")).is_null() }
}
/// The frame margins a see-through window keeps: all of it.
pub(crate) const MARGINS: [i32; 4] = [-1, -1, -1, -1];

type Extend = unsafe extern "system" fn(HWND, *const i32) -> i32;
type Enabled = unsafe extern "system" fn(*mut i32) -> i32;
#[repr(C)]
struct BlurBehind {
    flags: u32,
    enable: i32,
    region: *mut core::ffi::c_void,
    transition: i32,
}
type BlurBehindFn = unsafe extern "system" fn(HWND, *const BlurBehind) -> i32;
#[repr(C)]
struct Accent {
    state: u32,
    flags: u32,
    gradient: u32,
    animation: u32,
}
#[repr(C)]
struct Composition {
    attribute: u32,
    data: *mut core::ffi::c_void,
    size: usize,
}
type CompositionFn = unsafe extern "system" fn(HWND, *mut Composition) -> i32;

/// A dwmapi or user32 export, from a library that stays loaded.
unsafe fn export(
    library: *const u16,
    name: &core::ffi::CStr,
) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: Documented loader calls; dwmapi and user32 stay loaded once used.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let module = LoadLibraryW(library);
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, name.as_ptr().cast())
    }
}
fn composited() -> bool {
    // SAFETY: The export has the documented signature.
    unsafe {
        let Some(address) = export(w!("dwmapi.dll"), c"DwmIsCompositionEnabled") else {
            return false;
        };
        let enabled: Enabled = core::mem::transmute(address);
        let mut on = 0;
        enabled(&raw mut on) >= 0 && on != 0
    }
}

impl crate::Window {
    /// Compose the client at `opacity` (below 1 is see-through), blurred
    /// behind when `blur` is not 0. True when the window is see-through;
    /// false when it stays opaque (opacity 1, or no composition).
    pub fn set_background_opacity(&self, opacity: f64, blur: u8) -> bool {
        let window = self.handle();
        let was = active(window);
        let translucent = opacity < 1.0 && composited();
        // SAFETY: Scalar properties on this thread's live window; the
        // exports have their documented signatures.
        unsafe {
            if translucent {
                SetPropW(window, w!("V7Translucent"), 1_usize as _);
            } else {
                RemovePropW(window, w!("V7Translucent"));
            }
            if translucent
                && let Some(address) = export(w!("dwmapi.dll"), c"DwmExtendFrameIntoClientArea")
            {
                let extend: Extend = core::mem::transmute(address);
                extend(window, MARGINS.as_ptr());
            }
            if crate::caption::supported() {
                accent(window, translucent && blur != 0);
            } else if crate::caption::legacy() {
                blur_behind(window, translucent && blur == 0);
            }
        }
        if was && !translucent {
            // The chrome's own margins come back.
            if crate::caption::enabled(window) {
                crate::caption::frame(window);
            }
            // SAFETY: Read-only scalar property (the strip's height).
            let strip = unsafe { GetPropW(window, w!("V7TabHeight")) } as usize;
            crate::glass::refresh(window, u32::try_from(strip).unwrap_or(0));
        }
        translucent
    }
}
/// Windows 10+: blur behind the window, or not.
unsafe fn accent(window: HWND, blur: bool) {
    // SAFETY: The export has the documented (if undocumented-in-SDK)
    // signature; the data outlives the call.
    unsafe {
        let Some(address) = export(w!("user32.dll"), c"SetWindowCompositionAttribute") else {
            return;
        };
        let set: CompositionFn = core::mem::transmute(address);
        // ACCENT_ENABLE_BLURBEHIND (3), else ACCENT_DISABLED (0).
        let mut policy = Accent {
            state: if blur { 3 } else { 0 },
            flags: 0,
            gradient: 0,
            animation: 0,
        };
        let mut data = Composition {
            // WCA_ACCENT_POLICY.
            attribute: 19,
            data: (&raw mut policy).cast(),
            size: core::mem::size_of::<Accent>(),
        };
        set(window, &raw mut data);
    }
}
/// Windows 7 with Aero: see-through without blur (an empty blur region),
/// or the glass's own blur.
unsafe fn blur_behind(window: HWND, clear: bool) {
    // SAFETY: The export has the documented signature; the region is owned
    // here and deleted after the call (DWM keeps its own copy).
    unsafe {
        let Some(address) = export(w!("dwmapi.dll"), c"DwmEnableBlurBehindWindow") else {
            return;
        };
        let enable: BlurBehindFn = core::mem::transmute(address);
        let region = if clear {
            windows_sys::Win32::Graphics::Gdi::CreateRectRgn(0, 0, -1, -1)
        } else {
            core::ptr::null_mut()
        };
        let behind = BlurBehind {
            // DWM_BB_ENABLE | DWM_BB_BLURREGION.
            flags: if clear { 1 | 2 } else { 1 },
            enable: i32::from(clear),
            region: region.cast(),
            transition: 0,
        };
        enable(window, &raw const behind);
        if !region.is_null() {
            windows_sys::Win32::Graphics::Gdi::DeleteObject(region);
        }
    }
}
