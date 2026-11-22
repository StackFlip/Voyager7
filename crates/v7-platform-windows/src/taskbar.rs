//! Program progress on the taskbar button (`ITaskbarList3`, Windows 7 and
//! later), as `ConEmu` and Windows Terminal show OSC 9;4, and the tab
//! thumbnails of `taskbar_tabs`.
//!
//! One `TaskbarList` object serves every window of this UI thread. COM is
//! bound at run time through ole32, as the setup's shortcut code does, so the
//! executable imports nothing newer than Windows 7. If COM or the taskbar is
//! unavailable (Explorer not running, a server core shell), progress simply
//! does not appear there.
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU8, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    },
    core::GUID,
    w,
};
const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
const IID_TASKBAR_LIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);
const IID_TASKBAR_LIST4: GUID = GUID::from_u128(0xc43dc798_95d1_4bea_9030_bb99e2983a1a);
/// `ITaskbarList::HrInit`, `ITaskbarList3::SetProgressValue` and `SetProgressState`.
const HR_INIT: usize = 3;
const SET_PROGRESS_VALUE: usize = 9;
const SET_PROGRESS_STATE: usize = 10;
/// `ITaskbarList3::RegisterTab`, `UnregisterTab`, `SetTabOrder`, `SetTabActive`
/// and `ITaskbarList4::SetTabProperties`.
const REGISTER_TAB: usize = 11;
const UNREGISTER_TAB: usize = 12;
const SET_TAB_ORDER: usize = 13;
const SET_TAB_ACTIVE: usize = 14;
const SET_TAB_PROPERTIES: usize = 21;
/// The taskbar list, or null before the first use.
static LIST: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// The same object's `ITaskbarList4`, or null when it has none.
static LIST4: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// 0 untried, 1 available, 2 unavailable.
static STATUS: AtomicU8 = AtomicU8::new(0);

unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
    // SAFETY: Callers use documented slots on the successfully created interface.
    unsafe { *(*(object.cast::<*const *const c_void>())).add(index) }
}

fn list() -> Option<*mut c_void> {
    match STATUS.load(Ordering::Relaxed) {
        1 => return Some(LIST.load(Ordering::Relaxed)),
        2 => return None,
        _ => {}
    }
    STATUS.store(2, Ordering::Relaxed);
    // SAFETY: ole32 exports with their documented signatures; the created
    // object's reference is kept for the process lifetime.
    unsafe {
        let module = LoadLibraryW(w!("ole32.dll"));
        if module.is_null() {
            return None;
        }
        let initialize = GetProcAddress(module, c"CoInitializeEx".as_ptr().cast())?;
        let initialize: unsafe extern "system" fn(*const c_void, u32) -> i32 =
            core::mem::transmute(initialize);
        // Apartment-threaded on the UI thread. A thread already in another
        // apartment (RPC_E_CHANGED_MODE) can still create the object.
        let _ = initialize(ptr::null(), 2);
        let create = GetProcAddress(module, c"CoCreateInstance".as_ptr().cast())?;
        let create: unsafe extern "system" fn(
            *const GUID,
            *mut c_void,
            u32,
            *const GUID,
            *mut *mut c_void,
        ) -> i32 = core::mem::transmute(create);
        let mut object = ptr::null_mut();
        if create(
            &CLSID_TASKBAR_LIST,
            ptr::null_mut(),
            1,
            &IID_TASKBAR_LIST3,
            &raw mut object,
        ) < 0
            || object.is_null()
        {
            return None;
        }
        let init: unsafe extern "system" fn(*mut c_void) -> i32 =
            core::mem::transmute(method(object, HR_INIT));
        if init(object) < 0 {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                core::mem::transmute(method(object, 2));
            release(object);
            return None;
        }
        LIST.store(object, Ordering::Relaxed);
        // Windows 7 and later have ITaskbarList4; keep going without it.
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            core::mem::transmute(method(object, 0));
        let mut four = ptr::null_mut();
        if query(object, &IID_TASKBAR_LIST4, &raw mut four) >= 0 && !four.is_null() {
            LIST4.store(four, Ordering::Relaxed);
        }
    }
    STATUS.store(1, Ordering::Relaxed);
    Some(LIST.load(Ordering::Relaxed))
}

/// Set `window`'s button to `TBPF_*` `flags` and `value` percent.
pub(crate) fn set(window: HWND, flags: u32, value: u8) {
    assert!(value <= 100);
    let Some(list) = list() else {
        return;
    };
    assert!(!list.is_null());
    // SAFETY: Documented ITaskbarList3 slots on the live object, on its thread.
    unsafe {
        let state: unsafe extern "system" fn(*mut c_void, HWND, u32) -> i32 =
            core::mem::transmute(method(list, SET_PROGRESS_STATE));
        state(list, window, flags);
        // A value only shows in the normal, error and paused states.
        if flags & (2 | 4 | 8) != 0 {
            let progress: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> i32 =
                core::mem::transmute(method(list, SET_PROGRESS_VALUE));
            progress(list, window, u64::from(value), 100);
        }
    }
}

/// Register `tab` (a hidden proxy window) as a thumbnail in `main`'s group,
/// last in the group. False when the taskbar is unavailable.
pub(crate) fn register_tab(tab: HWND, main: HWND) -> bool {
    let Some(list) = list() else {
        return false;
    };
    // SAFETY: Documented ITaskbarList3 slots on the live object, on its thread.
    unsafe {
        let register: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> i32 =
            core::mem::transmute(method(list, REGISTER_TAB));
        if register(list, tab, main) < 0 {
            return false;
        }
    }
    order_tab(tab, ptr::null_mut());
    true
}

/// Remove `tab`'s thumbnail.
pub(crate) fn unregister_tab(tab: HWND) {
    let Some(list) = list() else {
        return;
    };
    // SAFETY: Documented ITaskbarList3 slot on the live object, on its thread.
    unsafe {
        let unregister: unsafe extern "system" fn(*mut c_void, HWND) -> i32 =
            core::mem::transmute(method(list, UNREGISTER_TAB));
        unregister(list, tab);
    }
}

/// Place `tab`'s thumbnail in front of `before`'s (null: last).
pub(crate) fn order_tab(tab: HWND, before: HWND) {
    let Some(list) = list() else {
        return;
    };
    // SAFETY: Documented ITaskbarList3 slot on the live object, on its thread.
    unsafe {
        let order: unsafe extern "system" fn(*mut c_void, HWND, HWND) -> i32 =
            core::mem::transmute(method(list, SET_TAB_ORDER));
        order(list, tab, before);
    }
}

/// Mark `tab` as `main`'s active tab.
pub(crate) fn activate_tab(tab: HWND, main: HWND) {
    let Some(list) = list() else {
        return;
    };
    // SAFETY: Documented ITaskbarList3 slot on the live object, on its thread.
    unsafe {
        let active: unsafe extern "system" fn(*mut c_void, HWND, HWND, u32) -> i32 =
            core::mem::transmute(method(list, SET_TAB_ACTIVE));
        active(list, tab, main, 0);
    }
}

/// `ITaskbarList4::SetTabProperties` `STPF_*` flags for `tab`, when available.
pub(crate) fn tab_properties(tab: HWND, flags: u32) {
    if list().is_none() {
        return;
    }
    let four = LIST4.load(Ordering::Relaxed);
    if four.is_null() {
        return;
    }
    // SAFETY: Documented ITaskbarList4 slot on the live object, on its thread.
    unsafe {
        let properties: unsafe extern "system" fn(*mut c_void, HWND, u32) -> i32 =
            core::mem::transmute(method(four, SET_TAB_PROPERTIES));
        properties(four, tab, flags);
    }
}
