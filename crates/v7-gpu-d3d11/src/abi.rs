//! Minimal COM ABI for the Windows 7 D3D11 interfaces (windows-sys omits COM).
use core::{ffi::c_void, ptr};
use windows_sys::Win32::Foundation::HWND;
pub type Raw = *mut c_void;
#[derive(Debug)]
pub struct Com(pub Raw);
impl Default for Com {
    fn default() -> Self {
        Self(ptr::null_mut())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Every Com owns one successful COM creation reference.
            unsafe {
                com!(self.0, 2, fn() -> u32;);
            }
        }
    }
}
macro_rules! com {
    ($object:expr, $slot:expr, fn($($ty:ty),*) -> $result:ty; $($arg:expr),*) => {{
        let object = $object;
        let table = *object.cast::<*const *const core::ffi::c_void>();
        let function: unsafe extern "system" fn(Raw, $($ty),*) -> $result = core::mem::transmute(*table.add($slot));
        function(object, $($arg),*)
    }};
}
pub(crate) use com;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub count: u32,
    pub quality: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub mips: u32,
    pub arrays: u32,
    pub format: u32,
    pub sample: Sample,
    pub usage: u32,
    pub bind: u32,
    pub access: u32,
    pub misc: u32,
}
#[repr(C)]
#[derive(Debug, Default)]
pub struct Buffer {
    pub bytes: u32,
    pub usage: u32,
    pub bind: u32,
    pub access: u32,
    pub misc: u32,
    pub stride: u32,
}
#[repr(C)]
#[derive(Debug)]
pub struct Data {
    pub pixels: *const c_void,
    pub pitch: u32,
    pub slice: u32,
}
#[repr(C)]
#[derive(Debug, Default)]
pub struct Mapped {
    pub data: Raw,
    pub pitch: u32,
    pub depth: u32,
}
#[repr(C)]
#[derive(Debug)]
pub struct Element {
    pub name: *const u8,
    pub index: u32,
    pub format: u32,
    pub slot: u32,
    pub offset: u32,
    pub class: u32,
    pub step: u32,
}
#[repr(C)]
#[derive(Debug, Default)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub numerator: u32,
    pub denominator: u32,
    pub format: u32,
    pub scanline: u32,
    pub scaling: u32,
}
#[repr(C)]
#[derive(Debug)]
pub struct Swap {
    pub mode: Mode,
    pub sample: Sample,
    pub usage: u32,
    pub count: u32,
    pub window: HWND,
    pub windowed: i32,
    pub effect: u32,
    pub flags: u32,
}
#[repr(C)]
#[derive(Debug)]
pub struct BlendTarget {
    pub enable: i32,
    pub source: u32,
    pub destination: u32,
    pub operation: u32,
    pub source_alpha: u32,
    pub destination_alpha: u32,
    pub operation_alpha: u32,
    pub mask: u8,
}
#[repr(C)]
#[derive(Debug)]
pub struct Blend {
    pub coverage: i32,
    pub independent: i32,
    pub targets: [BlendTarget; 8],
}
#[repr(C)]
#[derive(Debug)]
pub struct Sampler {
    pub filter: u32,
    pub u: u32,
    pub v: u32,
    pub w: u32,
    pub bias: f32,
    pub anisotropy: u32,
    pub comparison: u32,
    pub border: [f32; 4],
    pub min: f32,
    pub max: f32,
}
#[repr(C)]
#[derive(Debug)]
pub struct Rasterizer {
    pub fill: u32,
    pub cull: u32,
    pub counterclockwise: i32,
    pub depth_bias: i32,
    pub depth_clamp: f32,
    pub slope_bias: f32,
    pub depth_clip: i32,
    pub scissor: i32,
    pub multisample: i32,
    pub antialiased_line: i32,
}
#[link(name = "d3d11")]
unsafe extern "system" {
    pub fn D3D11CreateDeviceAndSwapChain(
        adapter: Raw,
        driver: u32,
        software: Raw,
        flags: u32,
        levels: *const u32,
        count: u32,
        sdk: u32,
        desc: *const Swap,
        swap: *mut Raw,
        device: *mut Raw,
        level: *mut u32,
        context: *mut Raw,
    ) -> i32;
}
pub fn check(result: i32) -> Result<(), i32> {
    if result < 0 { Err(result) } else { Ok(()) }
}
