//! The taskbar jump list (`ICustomDestinationList`, Windows 7 and later):
//! right-click Voyager7's taskbar button or Start menu entry to open a
//! window with any profile, as Windows Terminal and `ConEmu` offer.
//!
//! The list is the Tasks section, so it shows whatever Explorer's "recent
//! items" setting is. Explorer keeps it per user and `AppUserModelID`
//! (`app_id::APP_ID`) under `%APPDATA%\Microsoft\Windows\Recent\
//! CustomDestinations`; the uninstaller deletes it (`delete`). COM is bound
//! at run time through ole32, as in `taskbar`.
use alloc::{string::String, vec::Vec};
use core::{ffi::c_void, ptr};
use windows_sys::{
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    core::GUID,
    w,
};

/// One row of the jump list's Tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Task {
    /// Run this executable with `arguments`; `icon` is a file and index.
    Link {
        title: String,
        arguments: String,
        icon: Option<(String, i32)>,
        tooltip: String,
    },
    Separator,
}

/// At most this many tasks (profiles are capped at 64; Explorer shows
/// what fits).
pub const TASKS_MAX: usize = 80;

const CLSID_DESTINATION_LIST: GUID = GUID::from_u128(0x77f10cf0_3db5_4966_b520_b7c54fd35ed6);
const IID_CUSTOM_DESTINATION_LIST: GUID = GUID::from_u128(0x6332debf_87b5_4670_90c0_5e57b408a49e);
const CLSID_COLLECTION: GUID = GUID::from_u128(0x2d3468c1_36a7_43b6_ac24_d3f02fd9607a);
const IID_OBJECT_COLLECTION: GUID = GUID::from_u128(0x5632b1a4_e38a_400a_928a_d4cd63230295);
const IID_OBJECT_ARRAY: GUID = GUID::from_u128(0x92ca9dcd_5622_4bba_a805_5e9f541bd8c9);
const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const IID_SHELL_LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PROPERTY_STORE: GUID = GUID::from_u128(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
const TITLE: PropertyKey = PropertyKey {
    format: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9),
    id: 2,
};
const SEPARATOR: PropertyKey = PropertyKey {
    format: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    id: 6,
};
// ICustomDestinationList slots.
const SET_APP_ID: usize = 3;
const BEGIN_LIST: usize = 4;
const ADD_USER_TASKS: usize = 7;
const COMMIT_LIST: usize = 8;
const DELETE_LIST: usize = 10;
const ABORT_LIST: usize = 11;
// IShellLinkW slots.
const SET_DESCRIPTION: usize = 7;
const SET_ARGUMENTS: usize = 11;
const SET_ICON_LOCATION: usize = 17;
const SET_PATH: usize = 20;
// IObjectCollection::AddObject; IPropertyStore::SetValue and Commit.
const ADD_OBJECT: usize = 5;
const SET_VALUE: usize = 6;
const COMMIT: usize = 7;

#[repr(C)]
struct PropertyKey {
    format: GUID,
    id: u32,
}
/// A `PROPVARIANT` holding a `VT_LPWSTR` or `VT_BOOL`.
#[repr(C)]
struct Variant {
    kind: u16,
    reserved: [u16; 3],
    value: usize,
    padding: usize,
}

/// A COM interface pointer, released when dropped.
struct Object(*mut c_void);
impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: A live interface this wrapper owns one reference to.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                core::mem::transmute(method(self.0, 2));
            release(self.0);
        }
    }
}
unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
    // SAFETY: Callers use documented slots on a live interface.
    unsafe { *(*(object.cast::<*const *const c_void>())).add(index) }
}
fn check(status: i32) -> Result<(), i32> {
    if status < 0 { Err(status) } else { Ok(()) }
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(core::iter::once(0)).collect()
}

type Create =
    unsafe extern "system" fn(*const GUID, *mut c_void, u32, *const GUID, *mut *mut c_void) -> i32;
/// `CoCreateInstance`, with COM initialized on this (UI) thread.
fn creator() -> Result<Create, i32> {
    // SAFETY: ole32 exports with their documented signatures; COM stays
    // initialized (apartment-threaded) for the process, as in `taskbar`.
    unsafe {
        let module = LoadLibraryW(w!("ole32.dll"));
        if module.is_null() {
            return Err(126);
        }
        let initialize =
            GetProcAddress(module, c"CoInitializeEx".as_ptr().cast()).ok_or(127_i32)?;
        let initialize: unsafe extern "system" fn(*const c_void, u32) -> i32 =
            core::mem::transmute(initialize);
        let _ = initialize(ptr::null(), 2);
        let create = GetProcAddress(module, c"CoCreateInstance".as_ptr().cast()).ok_or(127_i32)?;
        Ok(core::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Create,
        >(create))
    }
}
fn create(create: Create, class: &GUID, interface: &GUID) -> Result<Object, i32> {
    let mut object = ptr::null_mut();
    // SAFETY: Documented in-process classes; one owned output.
    unsafe {
        check(create(
            class,
            ptr::null_mut(),
            1,
            interface,
            &raw mut object,
        ))?;
    }
    if object.is_null() {
        return Err(-1);
    }
    Ok(Object(object))
}
/// The destination list for `APP_ID`.
fn destination_list(new: Create) -> Result<Object, i32> {
    let list = create(new, &CLSID_DESTINATION_LIST, &IID_CUSTOM_DESTINATION_LIST)?;
    let id = crate::app_id::wide();
    // SAFETY: ICustomDestinationList::SetAppID with a terminated string.
    unsafe {
        let set: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            core::mem::transmute(method(list.0, SET_APP_ID));
        check(set(list.0, id.as_ptr()))?;
    }
    Ok(list)
}

/// Replace the jump list's tasks with `tasks` (at most `TASKS_MAX`), each
/// link running `executable`.
/// # Errors
/// The failing COM status; the previous list stays.
pub fn update(executable: &str, tasks: &[Task]) -> Result<(), i32> {
    let new = creator()?;
    let list = destination_list(new)?;
    // SAFETY: ICustomDestinationList slots on the live list; the removed
    // items' array is released at once (tasks cannot be removed by users).
    unsafe {
        let begin: unsafe extern "system" fn(
            *mut c_void,
            *mut u32,
            *const GUID,
            *mut *mut c_void,
        ) -> i32 = core::mem::transmute(method(list.0, BEGIN_LIST));
        let mut slots = 0;
        let mut removed = ptr::null_mut();
        check(begin(
            list.0,
            &raw mut slots,
            &IID_OBJECT_ARRAY,
            &raw mut removed,
        ))?;
        if !removed.is_null() {
            core::mem::drop(Object(removed));
        }
        let filled = fill(new, executable, tasks).and_then(|collection| {
            let add: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                core::mem::transmute(method(list.0, ADD_USER_TASKS));
            check(add(list.0, collection.0))?;
            let commit: unsafe extern "system" fn(*mut c_void) -> i32 =
                core::mem::transmute(method(list.0, COMMIT_LIST));
            check(commit(list.0))
        });
        if filled.is_err() {
            let abort: unsafe extern "system" fn(*mut c_void) -> i32 =
                core::mem::transmute(method(list.0, ABORT_LIST));
            abort(list.0);
        }
        filled
    }
}
/// The tasks as shell links in an object collection.
fn fill(new: Create, executable: &str, tasks: &[Task]) -> Result<Object, i32> {
    let collection = create(new, &CLSID_COLLECTION, &IID_OBJECT_COLLECTION)?;
    let path = wide(executable);
    for task in tasks.iter().take(TASKS_MAX) {
        let link = create(new, &CLSID_SHELL_LINK, &IID_SHELL_LINK)?;
        let store = query(&link, &IID_PROPERTY_STORE)?;
        // SAFETY: IShellLinkW slots on the live link, terminated strings
        // that outlive each call.
        unsafe {
            let set_text: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
                core::mem::transmute(method(link.0, SET_PATH));
            check(set_text(link.0, path.as_ptr()))?;
            match task {
                Task::Link {
                    title,
                    arguments,
                    icon,
                    tooltip,
                } => {
                    link_text(&link, SET_ARGUMENTS, arguments)?;
                    link_text(&link, SET_DESCRIPTION, tooltip)?;
                    let (file, index) = icon.clone().unwrap_or_else(|| (executable.into(), 0));
                    let file = wide(&file);
                    let set_icon: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
                        core::mem::transmute(method(link.0, SET_ICON_LOCATION));
                    check(set_icon(link.0, file.as_ptr(), index))?;
                    let title = wide(title);
                    set_property(&store, &TITLE, 31, title.as_ptr() as usize)?;
                }
                // VT_BOOL VARIANT_TRUE (-1 in its low 16 bits).
                Task::Separator => set_property(&store, &SEPARATOR, 11, 0xffff)?,
            }
            let commit: unsafe extern "system" fn(*mut c_void) -> i32 =
                core::mem::transmute(method(store.0, COMMIT));
            check(commit(store.0))?;
            let add: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                core::mem::transmute(method(collection.0, ADD_OBJECT));
            check(add(collection.0, link.0))?;
        }
    }
    Ok(collection)
}
fn query(object: &Object, interface: &GUID) -> Result<Object, i32> {
    let mut out = ptr::null_mut();
    // SAFETY: IUnknown::QueryInterface on a live object; one owned output.
    unsafe {
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            core::mem::transmute(method(object.0, 0));
        check(query(object.0, interface, &raw mut out))?;
    }
    if out.is_null() {
        return Err(-1);
    }
    Ok(Object(out))
}
fn link_text(link: &Object, slot: usize, text: &str) -> Result<(), i32> {
    let text = wide(text);
    // SAFETY: An IShellLinkW string setter; the string outlives the call.
    unsafe {
        let set: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            core::mem::transmute(method(link.0, slot));
        check(set(link.0, text.as_ptr()))
    }
}
fn set_property(store: &Object, key: &PropertyKey, kind: u16, value: usize) -> Result<(), i32> {
    let variant = Variant {
        kind,
        reserved: [0; 3],
        value,
        padding: 0,
    };
    // SAFETY: IPropertyStore::SetValue copies the value; a string it points
    // to outlives the call.
    unsafe {
        let set: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const Variant) -> i32 =
            core::mem::transmute(method(store.0, SET_VALUE));
        check(set(store.0, key, &raw const variant))
    }
}

/// Delete this user's jump list for `APP_ID` (the uninstaller).
/// # Errors
/// The failing COM status.
pub fn delete() -> Result<(), i32> {
    let list = destination_list(creator()?)?;
    let id = crate::app_id::wide();
    // SAFETY: ICustomDestinationList::DeleteList with a terminated string.
    unsafe {
        let delete: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            core::mem::transmute(method(list.0, DELETE_LIST));
        check(delete(list.0, id.as_ptr()))
    }
}
