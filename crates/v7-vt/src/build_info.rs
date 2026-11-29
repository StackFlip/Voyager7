//! libghostty-vt's own compile-time build configuration (`build_info.h`).
use alloc::string::String;
use core::ffi::c_void;

/// The Zig release that built the linked library.
pub const ZIG_VERSION: &str = env!("V7_VT_ZIG");
/// `git describe` of the vendored Ghostty source the library was built from.
pub const GHOSTTY_SOURCE: &str = env!("V7_VT_GHOSTTY");
/// How many Voyager7 patches (patches/ghostty) were applied to that source.
pub const PATCHES: &str = env!("V7_VT_PATCHES");

/// What the linked library reports about itself.
#[derive(Clone, Debug, Default)]
pub struct BuildInfo {
    /// The full version string, e.g. `1.4.1-dev+c7f68a7f4`.
    pub version: String,
    /// Zig's optimize mode: `Debug`, `ReleaseSafe`, `ReleaseSmall` or `ReleaseFast`.
    pub optimize: &'static str,
    pub simd: bool,
    pub kitty_graphics: bool,
}

#[repr(C)]
struct GhosttyString {
    ptr: *const u8,
    len: usize,
}
unsafe extern "C" {
    fn ghostty_build_info(data: i32, out: *mut c_void) -> i32;
}
fn flag(key: i32) -> bool {
    let mut value = false;
    // SAFETY: Boolean keys write one C bool.
    let ok = unsafe { ghostty_build_info(key, (&raw mut value).cast()) } == 0;
    ok && value
}

/// Query the linked libghostty-vt. Unknown or failed keys stay empty.
#[must_use]
pub fn build_info() -> BuildInfo {
    let mut info = BuildInfo {
        optimize: "unknown",
        simd: flag(1),
        kitty_graphics: flag(2),
        ..BuildInfo::default()
    };
    let mut mode = -1_i32;
    // SAFETY: GHOSTTY_BUILD_INFO_OPTIMIZE writes one C enum (int).
    if unsafe { ghostty_build_info(4, (&raw mut mode).cast()) } == 0 {
        info.optimize = match mode {
            0 => "Debug",
            1 => "ReleaseSafe",
            2 => "ReleaseSmall",
            3 => "ReleaseFast",
            _ => "unknown",
        };
    }
    let mut text = GhosttyString {
        ptr: core::ptr::null(),
        len: 0,
    };
    // SAFETY: GHOSTTY_BUILD_INFO_VERSION_STRING writes a static GhosttyString.
    if unsafe { ghostty_build_info(5, (&raw mut text).cast()) } == 0 && !text.ptr.is_null() {
        // SAFETY: The library returns `len` readable bytes of static storage.
        let bytes = unsafe { core::slice::from_raw_parts(text.ptr, text.len) };
        info.version = String::from_utf8_lossy(bytes).into_owned();
    }
    info
}
