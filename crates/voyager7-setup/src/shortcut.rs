//! Native shell links, persisted by Windows' own `ShellLink` implementation.
use crate::util::wide;
use core::ffi::c_void;
use windows_sys::{
    Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    core::GUID,
};
const CLASS: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const PERSIST: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
struct Object(*mut c_void);
impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: Every Object owns one successful QueryInterface/Create reference.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                core::mem::transmute(method(self.0, 2));
            release(self.0);
        }
    }
}
unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
    // SAFETY: Callers use documented slots on the successfully queried interface.
    unsafe { *(*(object.cast::<*const *const c_void>())).add(index) }
}
pub fn save(target: &str, path: &str) -> Result<(), u32> {
    // SAFETY: ole32 is loaded through the UI's historical COM imports. Binding
    // explicitly avoids windows-sys's Win8 combase import libraries.
    unsafe {
        let module = GetModuleHandleW(windows_sys::core::w!("ole32.dll"));
        let initialize =
            GetProcAddress(module, c"CoInitializeEx".as_ptr().cast()).ok_or(127_u32)?;
        let initialize: unsafe extern "system" fn(*const c_void, u32) -> i32 =
            core::mem::transmute(initialize);
        let status = initialize(core::ptr::null(), 2);
        if status < 0 {
            return Err(status.cast_unsigned());
        }
        let result = create(module, target, path);
        if let Some(address) = GetProcAddress(module, c"CoUninitialize".as_ptr().cast()) {
            let uninitialize: unsafe extern "system" fn() = core::mem::transmute(address);
            uninitialize();
        }
        result
    }
}
unsafe fn create(module: *mut c_void, target: &str, path: &str) -> Result<(), u32> {
    // SAFETY: COM signatures and interface IDs follow IShellLinkW/IPersistFile;
    // pointers and UTF-16 strings remain live through each synchronous call.
    unsafe {
        let create = GetProcAddress(module, c"CoCreateInstance".as_ptr().cast()).ok_or(127_u32)?;
        let create: unsafe extern "system" fn(
            *const GUID,
            *mut c_void,
            u32,
            *const GUID,
            *mut *mut c_void,
        ) -> i32 = core::mem::transmute(create);
        let mut pointer = core::ptr::null_mut();
        check(create(
            &CLASS,
            core::ptr::null_mut(),
            1,
            &LINK,
            &raw mut pointer,
        ))?;
        let link = Object(pointer);
        let set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            core::mem::transmute(method(link.0, 20));
        check(set_path(link.0, wide(target).as_ptr()))?;
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            core::mem::transmute(method(link.0, 0));
        if target.ends_with("\\voyager7.exe") {
            set_app_id(&link)?;
        }
        check(query(link.0, &PERSIST, &raw mut pointer))?;
        let persist = Object(pointer);
        let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
            core::mem::transmute(method(persist.0, 6));
        check(save(persist.0, wide(path).as_ptr(), 1))
    }
}
fn check(status: i32) -> Result<(), u32> {
    if status >= 0 {
        Ok(())
    } else {
        Err(status.cast_unsigned())
    }
}

// Documented IPropertyStore ABI. PROPVARIANT is 24 bytes on x64 (8-byte header,
// 16-byte union); VT_LPWSTR borrows our string until synchronous SetValue returns.
#[repr(C)]
struct PropertyKey {
    format: GUID,
    id: u32,
}
#[repr(C)]
struct StringVariant {
    kind: u16,
    reserved: [u16; 3],
    value: *const u16,
    padding: usize,
}
unsafe fn set_app_id(link: &Object) -> Result<(), u32> {
    const STORE: GUID = GUID::from_u128(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
    const KEY: PropertyKey = PropertyKey {
        format: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        id: 5,
    };
    // SAFETY: Query the documented property interface, retaining it through Commit.
    unsafe {
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            core::mem::transmute(method(link.0, 0));
        let mut pointer = core::ptr::null_mut();
        check(query(link.0, &STORE, &raw mut pointer))?;
        let store = Object(pointer);
        let id = v7_platform_windows::app_id::wide();
        let value = StringVariant {
            kind: 31,
            reserved: [0; 3],
            value: id.as_ptr(),
            padding: 0,
        };
        let set: unsafe extern "system" fn(
            *mut c_void,
            *const PropertyKey,
            *const StringVariant,
        ) -> i32 = core::mem::transmute(method(store.0, 6));
        check(set(store.0, &KEY, &raw const value))?;
        let commit: unsafe extern "system" fn(*mut c_void) -> i32 =
            core::mem::transmute(method(store.0, 7));
        check(commit(store.0))
    }
}
