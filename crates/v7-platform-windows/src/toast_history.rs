//! Withdraw a notification-area balloon's toast from the Windows 10+ Action
//! Center. Deleting the icon takes the balloon off the screen but leaves its
//! toast in the Action Center, filed under the process's `AppUserModelID`.
//! Ghostty withdraws a surface's notifications when it gets the focus or
//! closes, so Voyager7 removes that toast as well: it finds it in
//! `ToastNotificationHistory` by its text and removes it by the tag and group
//! the shell gave it.
//!
//! `WinRT` is bound at run time from combase.dll, which Windows 7 lacks: there
//! the balloon is all there is, and this does nothing.
#![allow(clippy::cast_possible_truncation)] // UTF-16 lengths of our own short strings.
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::core::{GUID, w};

/// The `AppUserModelID` `app_id::initialize` sets; the shell files the
/// balloons' toasts under it.
const APP_ID: &str = "MrPancakes39.Voyager7";
const MANAGER: &str = "Windows.UI.Notifications.ToastNotificationManager";
const IID_MANAGER_STATICS2: GUID = GUID::from_u128(0x7ab93c52_0e48_4750_ba9d_1a4113981847);
const IID_HISTORY2: GUID = GUID::from_u128(0x3bc3d253_2f31_4092_9129_8ad5abf067da);
const IID_TOAST2: GUID = GUID::from_u128(0x9dfb9fd1_143a_490e_90bf_b9fba7132de7);
const IID_XML_SERIALIZER: GUID = GUID::from_u128(0x5cc5b382_e6dd_4991_abef_06d8d2e7bd0c);
// Vtable slots after IInspectable's six.
const MANAGER_HISTORY: usize = 6;
const HISTORY_REMOVE_GROUPED_TAG_WITH_ID: usize = 8;
const HISTORY2_GET_HISTORY_WITH_ID: usize = 7;
const VIEW_GET_AT: usize = 6;
const VIEW_SIZE: usize = 7;
const TOAST_CONTENT: usize = 6;
const TOAST2_TAG: usize = 7;
const TOAST2_GROUP: usize = 9;
const XML_INNER_TEXT: usize = 7;

type Hstring = *mut c_void;
type Raw = unsafe extern "system" fn() -> isize;
type Create = unsafe extern "system" fn(*const u16, u32, *mut Hstring) -> i32;
type Delete = unsafe extern "system" fn(Hstring) -> i32;
type Buffer = unsafe extern "system" fn(Hstring, *mut u32) -> *const u16;
type Factory = unsafe extern "system" fn(Hstring, *const GUID, *mut *mut c_void) -> i32;
struct Api {
    create: Create,
    delete: Delete,
    buffer: Buffer,
    factory: Factory,
}

/// combase's entry points, looked up once: None before Windows 8.
fn api() -> Option<&'static Api> {
    static STATE: AtomicU8 = AtomicU8::new(0);
    static API: AtomicUsize = AtomicUsize::new(0);
    match STATE.load(Ordering::Relaxed) {
        // SAFETY: Set once below to a leaked, never-freed Api.
        1 => return Some(unsafe { &*(API.load(Ordering::Relaxed) as *const Api) }),
        2 => return None,
        _ => {}
    }
    STATE.store(2, Ordering::Relaxed);
    // SAFETY: combase exports with their documented signatures; the module
    // stays loaded for the process lifetime.
    let api = unsafe {
        let module = LoadLibraryW(w!("combase.dll"));
        if module.is_null() {
            return None;
        }
        let find = |name: &core::ffi::CStr| GetProcAddress(module, name.as_ptr().cast());
        // The UI thread joins a single-threaded apartment, as for the
        // taskbar; a thread already in one keeps it.
        let initialize: unsafe extern "system" fn(*const c_void, u32) -> i32 =
            core::mem::transmute(find(c"CoInitializeEx")?);
        let _ = initialize(ptr::null(), 2);
        Api {
            create: core::mem::transmute::<Raw, Create>(find(c"WindowsCreateString")?),
            delete: core::mem::transmute::<Raw, Delete>(find(c"WindowsDeleteString")?),
            buffer: core::mem::transmute::<Raw, Buffer>(find(c"WindowsGetStringRawBuffer")?),
            factory: core::mem::transmute::<Raw, Factory>(find(c"RoGetActivationFactory")?),
        }
    };
    let leaked = alloc::boxed::Box::leak(alloc::boxed::Box::new(api));
    API.store(ptr::from_ref(leaked) as usize, Ordering::Relaxed);
    STATE.store(1, Ordering::Relaxed);
    Some(leaked)
}

/// An owned HSTRING.
struct Text<'a>(&'a Api, Hstring);
impl<'a> Text<'a> {
    fn new(api: &'a Api, text: &str) -> Option<Self> {
        let wide: alloc::vec::Vec<u16> = text.encode_utf16().collect();
        let mut out = ptr::null_mut();
        // SAFETY: The buffer is valid for its length during the call.
        (unsafe { (api.create)(wide.as_ptr(), wide.len() as u32, &raw mut out) } >= 0)
            .then_some(Self(api, out))
    }
    fn units(&self) -> &[u16] {
        let mut length = 0;
        // SAFETY: A live HSTRING (null is the empty string).
        let data = unsafe { (self.0.buffer)(self.1, &raw mut length) };
        if data.is_null() {
            return &[];
        }
        // SAFETY: The HSTRING owns `length` units until it is deleted.
        unsafe { core::slice::from_raw_parts(data, length as usize) }
    }
}
impl Drop for Text<'_> {
    fn drop(&mut self) {
        // SAFETY: Ours, deleted once.
        unsafe { (self.0.delete)(self.1) };
    }
}

/// An owned COM interface pointer.
struct Com(*mut c_void);
impl Com {
    fn slot(&self, index: usize) -> *const c_void {
        // SAFETY: A live interface: its first field points to its vtable,
        // which has at least `index + 1` entries for the interfaces used here.
        unsafe { *(*(self.0 as *const *const *const c_void)).add(index) }
    }
    fn query(&self, iid: &GUID) -> Option<Self> {
        let mut out = ptr::null_mut();
        // SAFETY: IUnknown::QueryInterface.
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            unsafe { core::mem::transmute(self.slot(0)) };
        // SAFETY: A live interface; out receives an owned reference.
        (unsafe { query(self.0, iid, &raw mut out) } >= 0 && !out.is_null()).then_some(Self(out))
    }
    /// A getter returning an interface (or an HSTRING, as `Com`'s pointer).
    fn get(&self, index: usize) -> Option<*mut c_void> {
        let mut out = ptr::null_mut();
        // SAFETY: The slot is a `HRESULT (this, out)` getter on this interface.
        let call: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            unsafe { core::mem::transmute(self.slot(index)) };
        // SAFETY: A live interface; out receives an owned value.
        (unsafe { call(self.0, &raw mut out) } >= 0).then_some(out)
    }
    fn object(&self, index: usize) -> Option<Self> {
        self.get(index).filter(|p| !p.is_null()).map(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: IUnknown::Release of our reference.
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            unsafe { core::mem::transmute(self.slot(2)) };
        // SAFETY: Released once.
        unsafe { release(self.0) };
    }
}

fn contains(haystack: &[u16], needle: &[u16]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
}

/// Whether Windows has the Action Center (8 and later: `WinRT`).
pub(crate) fn available() -> bool {
    api().is_some()
}

/// Remove Voyager7's Action Center toasts whose text holds `title` and
/// `body`, except the newest `keep` of them (other notifications with the
/// same text still shown). Nothing before Windows 8 or when `WinRT` fails.
pub(crate) fn remove(title: &str, body: &str, keep: usize) {
    let Some(api) = api() else {
        return;
    };
    if withdraw(api, title, body, keep).is_none() {
        crate::debug("Voyager7: a notification could not be removed from the Action Center\n");
    }
}

/// Which of these notifications (title, body) still have a toast in the
/// Action Center. None before Windows 8 or when `WinRT` fails.
pub(crate) fn present(texts: &[(&str, &str)]) -> Option<alloc::vec::Vec<bool>> {
    let api = api()?;
    let (_, toasts) = history(api)?;
    Some(
        texts
            .iter()
            .map(|(title, body)| {
                let (title, body) = (wide(title), wide(body));
                toasts.iter().any(|t| matches(&t.text, &title, &body))
            })
            .collect(),
    )
}

/// A toast's text, and the tag and group the shell gave it.
struct Toast<'a> {
    text: alloc::vec::Vec<u16>,
    names: Option<(Text<'a>, Text<'a>)>,
}

fn wide(text: &str) -> alloc::vec::Vec<u16> {
    text.encode_utf16().collect()
}

fn matches(text: &[u16], title: &[u16], body: &[u16]) -> bool {
    contains(text, title) && contains(text, body)
}

/// The history and Voyager7's toasts in it, in its order.
fn history(api: &Api) -> Option<(Com, alloc::vec::Vec<Toast<'_>>)> {
    let class = Text::new(api, MANAGER)?;
    let app = Text::new(api, APP_ID)?;
    let mut factory = ptr::null_mut();
    // SAFETY: Valid HSTRING and IID; out receives an owned reference.
    if unsafe { (api.factory)(class.1, &IID_MANAGER_STATICS2, &raw mut factory) } < 0
        || factory.is_null()
    {
        return None;
    }
    let manager = Com(factory);
    let history = manager.object(MANAGER_HISTORY)?;
    let listing = history.query(&IID_HISTORY2)?;
    let mut list = ptr::null_mut();
    // SAFETY: GetHistoryWithId(appId, out view).
    let get: unsafe extern "system" fn(*mut c_void, Hstring, *mut *mut c_void) -> i32 =
        unsafe { core::mem::transmute(listing.slot(HISTORY2_GET_HISTORY_WITH_ID)) };
    // SAFETY: Live interface and HSTRING; out receives an owned view.
    if unsafe { get(listing.0, app.1, &raw mut list) } < 0 || list.is_null() {
        return None;
    }
    let view = Com(list);
    let mut size = 0_u32;
    // SAFETY: IVectorView::get_Size(out u32).
    let count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
        unsafe { core::mem::transmute(view.slot(VIEW_SIZE)) };
    // SAFETY: Live view; out is ours.
    if unsafe { count(view.0, &raw mut size) } < 0 {
        return None;
    }
    // SAFETY: IVectorView<ToastNotification>::GetAt(index, out).
    let get_at: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        unsafe { core::mem::transmute(view.slot(VIEW_GET_AT)) };
    let mut toasts = alloc::vec::Vec::new();
    for index in 0..size {
        let mut item = ptr::null_mut();
        // SAFETY: Index below the view's size; out receives an owned toast.
        if unsafe { get_at(view.0, index, &raw mut item) } < 0 || item.is_null() {
            continue;
        }
        let toast = Com(item);
        let Some(text) = toast
            .object(TOAST_CONTENT)
            .and_then(|document| document.query(&IID_XML_SERIALIZER))
            .and_then(|xml| xml.get(XML_INNER_TEXT))
            .map(|h| Text(api, h))
        else {
            continue;
        };
        let names = toast.query(&IID_TOAST2).and_then(|names| {
            let tag = names.get(TOAST2_TAG).map(|h| Text(api, h));
            let group = names.get(TOAST2_GROUP).map(|h| Text(api, h));
            tag.zip(group)
        });
        toasts.push(Toast {
            text: text.units().into(),
            names,
        });
    }
    Some((history, toasts))
}

fn withdraw(api: &Api, title: &str, body: &str, keep: usize) -> Option<()> {
    let app = Text::new(api, APP_ID)?;
    let (history, toasts) = history(api)?;
    let (title, body) = (wide(title), wide(body));
    let found: alloc::vec::Vec<_> = toasts
        .iter()
        .filter(|t| matches(&t.text, &title, &body))
        .filter_map(|t| t.names.as_ref())
        .collect();
    // SAFETY: RemoveGroupedTagWithId(tag, group, appId).
    let remove: unsafe extern "system" fn(*mut c_void, Hstring, Hstring, Hstring) -> i32 =
        unsafe { core::mem::transmute(history.slot(HISTORY_REMOVE_GROUPED_TAG_WITH_ID)) };
    // Listed first: removing changes the history under the view.
    for (tag, group) in found.iter().take(found.len().saturating_sub(keep)) {
        // SAFETY: Live interface and HSTRINGs.
        if unsafe { remove(history.0, tag.1, group.1, app.1) } < 0 {
            return None;
        }
    }
    Some(())
}
