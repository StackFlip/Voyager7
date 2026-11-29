//! `voyager7 +version`: which D3D11 device the Renderer would get, without a
//! window or swap chain. Same driver and feature-level order as the Renderer.
use crate::abi::{Com, D3D11CreateDeviceAndSwapChain, Raw, com};
use alloc::string::String;
use core::ptr;
use windows_sys::core::GUID;

/// The device a new Renderer would create.
#[derive(Debug)]
pub struct Probe {
    /// WARP (software): hardware creation failed.
    pub warp: bool,
    /// `D3D_FEATURE_LEVEL`, e.g. 0xb000 for `11_0`.
    pub feature_level: u32,
    /// `DXGI_ADAPTER_DESC::Description`.
    pub adapter: String,
    pub vendor: u32,
    pub device: u32,
}
#[repr(C)]
struct AdapterDesc {
    description: [u16; 128],
    vendor: u32,
    device: u32,
    subsystem: u32,
    revision: u32,
    memory: [usize; 3],
    luid: [u32; 2],
}

/// Create (and drop) a device-only D3D11 device: hardware, then WARP.
/// # Errors
/// Returns the last creation HRESULT when neither driver works.
pub fn probe() -> Result<Probe, i32> {
    let mut error = -1;
    for driver in [1_u32, 5] {
        for level in [0xb100_u32, 0xb000, 0xa100, 0xa000] {
            let (mut device, mut context, mut got) = (Com::default(), Com::default(), 0);
            // SAFETY: Device-only creation; the out pointers own the returned references.
            error = unsafe {
                D3D11CreateDeviceAndSwapChain(
                    ptr::null_mut(),
                    driver,
                    ptr::null_mut(),
                    0,
                    &raw const level,
                    1,
                    7,
                    ptr::null(),
                    ptr::null_mut(),
                    &raw mut device.0,
                    &raw mut got,
                    &raw mut context.0,
                )
            };
            if error >= 0 {
                let mut probe = Probe {
                    warp: driver == 5,
                    feature_level: got,
                    adapter: String::new(),
                    vendor: 0,
                    device: 0,
                };
                describe(&device, &mut probe);
                return Ok(probe);
            }
        }
    }
    Err(error)
}
fn describe(device: &Com, probe: &mut Probe) {
    let iid = GUID::from_u128(0x54ec77fa_1377_44e6_8c32_88fd5f44c84c);
    let (mut dxgi, mut adapter) = (Com::default(), Com::default());
    // SAFETY: IDXGIDevice slot 7 is GetAdapter and IDXGIAdapter slot 8 is
    // GetDesc; each returned reference is owned by a Com.
    unsafe {
        if com!(device.0,0,fn(*const GUID,*mut Raw)->i32;&raw const iid,&raw mut dxgi.0) < 0
            || com!(dxgi.0,7,fn(*mut Raw)->i32;&raw mut adapter.0) < 0
        {
            return;
        }
        let mut desc: AdapterDesc = core::mem::zeroed();
        if com!(adapter.0,8,fn(*mut AdapterDesc)->i32;&raw mut desc) < 0 {
            return;
        }
        let end = desc.description.iter().position(|&c| c == 0).unwrap_or(128);
        probe.adapter = String::from_utf16_lossy(desc.description.get(..end).unwrap_or_default());
        probe.vendor = desc.vendor;
        probe.device = desc.device;
    }
}
