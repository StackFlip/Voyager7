//! Files and text dropped on a terminal window from another program.
//!
//! An OLE drop target (`RegisterDragDrop`, Windows 2000 and later) accepts
//! Explorer's file lists (`CF_HDROP`) and dragged text (`CF_UNICODETEXT`). It
//! never reports a move, so a source never deletes what was dropped, and it
//! shows the shell's drag image with a "Paste path" caption
//! (`IDropTargetHelper`, `DROPDESCRIPTION`, Vista and later).
//!
//! An elevated window cannot be an OLE target for a program that is not:
//! User Interface Privilege Isolation blocks the calls. There the window
//! accepts `WM_DROPFILES` instead (`DragAcceptFiles`, with the three messages
//! Explorer's file drop sends let through the message filter), so files
//! still drop from Explorer; text drops do not.
//!
//! A drop only queues what was dropped for its window and wakes it
//! (`take`): the paste, and any paste confirmation, run after the source's
//! drag loop has returned. COM is bound at run time through ole32, as in
//! `taskbar`.
use alloc::{boxed::Box, string::String, vec::Vec};
use core::{
    cell::Cell,
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, POINTL},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            Threading::GetCurrentThreadId,
        },
        UI::Shell::HDROP,
    },
    core::GUID,
    w,
};

/// What was dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropContent {
    /// File system paths, in the source's order.
    Paths(Vec<String>),
    Text(String),
}
/// A drop on a window, at a point in its client area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub point: (i32, i32),
    pub content: DropContent,
}

const IID_UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_DROP_TARGET: GUID = GUID::from_u128(0x00000122_0000_0000_c000_000000000046);
const CLSID_DRAG_DROP_HELPER: GUID = GUID::from_u128(0x4657278a_411b_11d2_839a_00c04fd918d0);
const IID_DROP_TARGET_HELPER: GUID = GUID::from_u128(0x4657278b_411b_11d2_839a_00c04fd918d0);
const CF_UNICODETEXT: u16 = 13;
const CF_HDROP: u16 = 15;
const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_LINK: u32 = 4;
/// `DROPIMAGE_INVALID`: no description; the shell's default caption.
const DROPIMAGE_INVALID: i32 = -1;
const WM_DROPFILES: u32 = 0x0233;
const WM_COPYDATA: u32 = 0x004a;
const WM_COPYGLOBALDATA: u32 = 0x0049;
/// At most this many UTF-16 units of dropped text (32 MiB), as a paste's
/// own bound keeps one drop from exhausting memory.
const TEXT_UNITS_MAX: usize = 16 * 1024 * 1024;
/// At most this many drops wait for their windows (one per window is usual).
const PENDING_MAX: usize = 16;

#[repr(C)]
struct FormatEtc {
    format: u16,
    device: *mut c_void,
    aspect: u32,
    index: i32,
    medium: u32,
}
impl FormatEtc {
    /// `DVASPECT_CONTENT` in global memory (`TYMED_HGLOBAL`).
    fn global(format: u16) -> Self {
        Self {
            format,
            device: ptr::null_mut(),
            aspect: 1,
            index: -1,
            medium: 1,
        }
    }
}
#[repr(C)]
struct StgMedium {
    medium: u32,
    global: *mut c_void,
    release: *mut c_void,
}
#[repr(C)]
struct DropDescription {
    image: i32,
    message: [u16; 260],
    insert: [u16; 260],
}

#[repr(C)]
struct Vtable {
    query: unsafe extern "system" fn(*mut Target, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut Target) -> u32,
    release: unsafe extern "system" fn(*mut Target) -> u32,
    enter: unsafe extern "system" fn(*mut Target, *mut c_void, u32, POINTL, *mut u32) -> i32,
    over: unsafe extern "system" fn(*mut Target, u32, POINTL, *mut u32) -> i32,
    leave: unsafe extern "system" fn(*mut Target) -> i32,
    drop: unsafe extern "system" fn(*mut Target, *mut c_void, u32, POINTL, *mut u32) -> i32,
}
static VTABLE: Vtable = Vtable {
    query,
    add_ref,
    release,
    enter: drag_enter,
    over: drag_over,
    leave: drag_leave,
    drop: drop_here,
};

/// One window's `IDropTarget`. OLE owns it after `RegisterDragDrop` and
/// frees it on the last `Release` (after `RevokeDragDrop`).
#[repr(C)]
struct Target {
    vtable: *const Vtable,
    references: AtomicU32,
    window: HWND,
    /// The shell's `IDropTargetHelper`, or null without one.
    helper: *mut c_void,
    release_medium: ReleaseStgMedium,
    /// The data object over the window (referenced), or null.
    data: Cell<*mut c_void>,
    /// The caption's kind of item while a drag is over the window; None
    /// when it holds nothing to paste.
    accepted: Cell<Option<Kind>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Paths(u32),
    Text,
}

unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
    // SAFETY: Callers use documented slots on a live interface.
    unsafe { *(*(object.cast::<*const *const c_void>())).add(index) }
}

unsafe extern "system" fn query(this: *mut Target, id: *const GUID, out: *mut *mut c_void) -> i32 {
    // SAFETY: COM passes a live object, a valid IID and an output slot.
    unsafe {
        if out.is_null() || id.is_null() {
            return 0x8000_4003_u32.cast_signed(); // E_POINTER
        }
        if same(&*id, &IID_UNKNOWN) || same(&*id, &IID_DROP_TARGET) {
            add_ref(this);
            *out = this.cast();
            return 0;
        }
        *out = ptr::null_mut();
        0x8000_4002_u32.cast_signed() // E_NOINTERFACE
    }
}
fn same(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}
unsafe extern "system" fn add_ref(this: *mut Target) -> u32 {
    // SAFETY: COM holds a reference to the live object.
    unsafe { (*this).references.fetch_add(1, Ordering::Relaxed) + 1 }
}
unsafe extern "system" fn release(this: *mut Target) -> u32 {
    // SAFETY: COM holds a reference; the last one frees the Box `register` made.
    unsafe {
        let left = (*this).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            forget_data(&*this);
            let helper = (*this).helper;
            if !helper.is_null() {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    core::mem::transmute(method(helper, 2));
                release(helper);
            }
            core::mem::drop(Box::from_raw(this));
        }
        left
    }
}

/// Copy when the source allows it, else link; never a move.
fn effect(allowed: u32) -> u32 {
    if allowed & DROPEFFECT_COPY != 0 {
        DROPEFFECT_COPY
    } else {
        allowed & DROPEFFECT_LINK
    }
}

unsafe extern "system" fn drag_enter(
    this: *mut Target,
    data: *mut c_void,
    _keys: u32,
    point: POINTL,
    chosen: *mut u32,
) -> i32 {
    // SAFETY: COM passes the live target, data object and effect slot.
    unsafe {
        let target = &*this;
        forget_data(target);
        let kind = if data.is_null() {
            None
        } else {
            kind(target, data)
        };
        let shown = match kind {
            Some(_) if !chosen.is_null() => effect(*chosen),
            _ => 0,
        };
        target.accepted.set(kind.filter(|_| shown != 0));
        if !chosen.is_null() {
            *chosen = shown;
        }
        if !data.is_null() {
            let add: unsafe extern "system" fn(*mut c_void) -> u32 =
                core::mem::transmute(method(data, 1));
            add(data);
            target.data.set(data);
            describe(data, target.accepted.get(), shown);
        }
        if !target.helper.is_null() {
            let helper_enter: unsafe extern "system" fn(
                *mut c_void,
                HWND,
                *mut c_void,
                *const POINT,
                u32,
            ) -> i32 = core::mem::transmute(method(target.helper, 3));
            let point = POINT {
                x: point.x,
                y: point.y,
            };
            helper_enter(target.helper, target.window, data, &raw const point, shown);
        }
        0
    }
}
unsafe extern "system" fn drag_over(
    this: *mut Target,
    _keys: u32,
    point: POINTL,
    chosen: *mut u32,
) -> i32 {
    // SAFETY: COM passes the live target and effect slot.
    unsafe {
        let target = &*this;
        let mut shown = 0;
        if !chosen.is_null() {
            if target.accepted.get().is_some() {
                shown = effect(*chosen);
            }
            *chosen = shown;
        }
        if !target.helper.is_null() {
            let helper_over: unsafe extern "system" fn(*mut c_void, *const POINT, u32) -> i32 =
                core::mem::transmute(method(target.helper, 5));
            let point = POINT {
                x: point.x,
                y: point.y,
            };
            helper_over(target.helper, &raw const point, shown);
        }
        0
    }
}
unsafe extern "system" fn drag_leave(this: *mut Target) -> i32 {
    // SAFETY: COM passes the live target.
    unsafe {
        let target = &*this;
        if !target.helper.is_null() {
            let helper_leave: unsafe extern "system" fn(*mut c_void) -> i32 =
                core::mem::transmute(method(target.helper, 4));
            helper_leave(target.helper);
        }
        let data = target.data.get();
        if !data.is_null() {
            describe(data, None, 0);
        }
        forget_data(target);
        target.accepted.set(None);
        0
    }
}
unsafe extern "system" fn drop_here(
    this: *mut Target,
    data: *mut c_void,
    _keys: u32,
    point: POINTL,
    chosen: *mut u32,
) -> i32 {
    // SAFETY: COM passes the live target, data object and effect slot.
    unsafe {
        let target = &*this;
        let mut shown = 0;
        if !chosen.is_null() {
            if target.accepted.get().is_some() {
                shown = effect(*chosen);
            }
            *chosen = shown;
        }
        if !target.helper.is_null() {
            let helper_drop: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *const POINT,
                u32,
            ) -> i32 = core::mem::transmute(method(target.helper, 6));
            let point = POINT {
                x: point.x,
                y: point.y,
            };
            helper_drop(target.helper, data, &raw const point, shown);
        }
        let content = (shown != 0 && !data.is_null())
            .then(|| read(target, data))
            .flatten();
        forget_data(target);
        target.accepted.set(None);
        if let Some(content) = content {
            queue(
                target.window,
                client(target.window, point.x, point.y),
                content,
            );
        }
        0
    }
}

/// Release the data object `drag_enter` kept.
fn forget_data(target: &Target) {
    let data = target.data.replace(ptr::null_mut());
    if !data.is_null() {
        // SAFETY: `drag_enter` added this reference to the live data object.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                core::mem::transmute(method(data, 2));
            release(data);
        }
    }
}

/// What `data` holds that a terminal pastes: a file list (with its count)
/// before text.
unsafe fn kind(target: &Target, data: *mut c_void) -> Option<Kind> {
    // SAFETY: A live data object; the medium is released after reading.
    unsafe {
        if let Some(medium) = get(data, CF_HDROP) {
            let count = windows_sys::Win32::UI::Shell::DragQueryFileW(
                medium.global as HDROP,
                u32::MAX,
                ptr::null_mut(),
                0,
            );
            release_medium(target, medium);
            return (count > 0).then_some(Kind::Paths(count));
        }
        let query: unsafe extern "system" fn(*mut c_void, *const FormatEtc) -> i32 =
            core::mem::transmute(method(data, 5));
        let format = FormatEtc::global(CF_UNICODETEXT);
        (query(data, &raw const format) == 0).then_some(Kind::Text)
    }
}
unsafe fn get(data: *mut c_void, format: u16) -> Option<StgMedium> {
    // SAFETY: `IDataObject::GetData` on a live object with an owned output.
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *const FormatEtc, *mut StgMedium) -> i32 =
            core::mem::transmute(method(data, 3));
        let mut medium = StgMedium {
            medium: 0,
            global: ptr::null_mut(),
            release: ptr::null_mut(),
        };
        let format = FormatEtc::global(format);
        let status = get(data, &raw const format, &raw mut medium);
        (status >= 0 && medium.medium == 1 && !medium.global.is_null()).then_some(medium)
    }
}
fn release_medium(target: &Target, mut medium: StgMedium) {
    // SAFETY: A medium `get` received, released exactly once.
    unsafe { (target.release_medium)(&raw mut medium) }
}
unsafe fn read(target: &Target, data: *mut c_void) -> Option<DropContent> {
    // SAFETY: A live data object; each medium is released after reading.
    unsafe {
        if let Some(medium) = get(data, CF_HDROP) {
            let paths = files(medium.global as HDROP);
            release_medium(target, medium);
            return (!paths.is_empty()).then_some(DropContent::Paths(paths));
        }
        let medium = get(data, CF_UNICODETEXT)?;
        let text = text(medium.global);
        release_medium(target, medium);
        text.filter(|t| !t.is_empty()).map(DropContent::Text)
    }
}

/// A file list's paths: at most one more than a drop pastes, so the paste
/// can say there were too many.
fn files(drop: HDROP) -> Vec<String> {
    use windows_sys::Win32::UI::Shell::DragQueryFileW;
    let limit = v7_core::drop_paths::DROPPED_ITEMS_MAX + 1;
    // SAFETY: A live HDROP; each buffer holds the reported length and a NUL.
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0);
        let mut paths = Vec::with_capacity((count as usize).min(limit));
        for index in 0..count.min(u32::try_from(limit).unwrap_or(u32::MAX)) {
            let length = DragQueryFileW(drop, index, ptr::null_mut(), 0);
            if length == 0 {
                continue;
            }
            let mut buffer = alloc::vec![0_u16; length as usize + 1];
            let copied = DragQueryFileW(drop, index, buffer.as_mut_ptr(), length + 1);
            buffer.truncate(copied as usize);
            paths.push(String::from_utf16_lossy(&buffer));
        }
        paths
    }
}
/// The text in a `CF_UNICODETEXT` global, up to its NUL.
fn text(global: *mut c_void) -> Option<String> {
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    // SAFETY: A live global from GetData, read within its size while locked.
    unsafe {
        let units = (GlobalSize(global) / 2).min(TEXT_UNITS_MAX);
        let start = GlobalLock(global).cast::<u16>();
        if start.is_null() {
            return None;
        }
        let all = core::slice::from_raw_parts(start, units);
        let end = all.iter().position(|unit| *unit == 0).unwrap_or(units);
        let text = String::from_utf16_lossy(all.get(..end).unwrap_or_default());
        GlobalUnlock(global);
        Some(text)
    }
}

/// The drag image's caption: what a drop here pastes, or the shell's own
/// again when the drag leaves (`DROPIMAGE_INVALID`).
fn describe(data: *mut c_void, kind: Option<Kind>, shown: u32) {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    };
    let mut description = DropDescription {
        image: DROPIMAGE_INVALID,
        message: [0; 260],
        insert: [0; 260],
    };
    if let Some(kind) = kind {
        description.image = i32::try_from(shown).unwrap_or(DROPIMAGE_INVALID);
        let (message, insert) = match kind {
            Kind::Paths(1) => (String::from("Paste path"), String::new()),
            Kind::Paths(count) => (String::from("Paste %1 paths"), alloc::format!("{count}")),
            Kind::Text => (String::from("Paste text"), String::new()),
        };
        for (slot, unit) in description.message.iter_mut().zip(message.encode_utf16()) {
            *slot = unit;
        }
        for (slot, unit) in description.insert.iter_mut().zip(insert.encode_utf16()) {
            *slot = unit;
        }
    }
    // SAFETY: A live data object takes ownership of the global on success
    // (fRelease); on failure it is freed here.
    unsafe {
        let format = windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW(w!(
            "DropDescription"
        ));
        if format == 0 {
            return;
        }
        let size = core::mem::size_of::<DropDescription>();
        let global = GlobalAlloc(GMEM_MOVEABLE, size);
        if global.is_null() {
            return;
        }
        let at = GlobalLock(global);
        if at.is_null() {
            GlobalFree(global);
            return;
        }
        ptr::copy_nonoverlapping(ptr::from_ref(&description).cast::<u8>(), at.cast(), size);
        GlobalUnlock(global);
        let set: unsafe extern "system" fn(
            *mut c_void,
            *const FormatEtc,
            *const StgMedium,
            i32,
        ) -> i32 = core::mem::transmute(method(data, 7));
        let medium = StgMedium {
            medium: 1,
            global,
            release: ptr::null_mut(),
        };
        let format = FormatEtc::global(u16::try_from(format).unwrap_or(0));
        if set(data, &raw const format, &raw const medium, 1) < 0 {
            GlobalFree(global);
        }
    }
}

/// A screen point in `window`'s client area.
fn client(window: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut point = POINT { x, y };
    // SAFETY: A live window of this thread and one output point.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut point);
    }
    (point.x, point.y)
}

/// Drops waiting for their windows, read and changed on the UI thread only.
struct Pending {
    thread: u32,
    drops: Vec<(usize, Dropped)>,
}
static PENDING: AtomicPtr<Pending> = AtomicPtr::new(ptr::null_mut());
fn pending() -> &'static mut Pending {
    // SAFETY: GetCurrentThreadId has no preconditions.
    let thread = unsafe { GetCurrentThreadId() };
    let mut list = PENDING.load(Ordering::Relaxed);
    if list.is_null() {
        list = Box::into_raw(Box::new(Pending {
            thread,
            drops: Vec::with_capacity(2),
        }));
        PENDING.store(list, Ordering::Relaxed);
    }
    // SAFETY: Created once and never freed; only its thread (asserted)
    // uses it, and never re-entrantly (no call out while borrowed).
    let list = unsafe { &mut *list };
    assert!(list.thread == thread);
    list
}
/// Keep `content` for `window` and wake it. A message carries no pointer:
/// any program can post one.
fn queue(window: HWND, point: (i32, i32), content: DropContent) {
    let list = pending();
    list.drops.retain(|(at, _)| *at != window as usize);
    if list.drops.len() >= PENDING_MAX {
        list.drops.remove(0);
    }
    list.drops
        .push((window as usize, Dropped { point, content }));
    assert!(list.drops.len() <= PENDING_MAX);
    // SAFETY: Posting to a window of this thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
            window,
            crate::window::WM_WAKE,
            0,
            0,
        );
    }
}
/// The drop waiting for `window`, if any.
pub(crate) fn take(window: HWND) -> Option<Dropped> {
    let list = pending();
    let at = list.drops.iter().position(|(w, _)| *w == window as usize)?;
    Some(list.drops.remove(at).1)
}

type OleInitialize = unsafe extern "system" fn(*mut c_void) -> i32;
type RegisterDragDrop = unsafe extern "system" fn(HWND, *mut c_void) -> i32;
type RevokeDragDrop = unsafe extern "system" fn(HWND) -> i32;
type ReleaseStgMedium = unsafe extern "system" fn(*mut StgMedium);
type CoCreateInstance =
    unsafe extern "system" fn(*const GUID, *mut c_void, u32, *const GUID, *mut *mut c_void) -> i32;

/// Accept drops on `window`: an OLE target, or `WM_DROPFILES` when this
/// process is elevated. Nothing happens where OLE is unavailable.
pub(crate) fn register(window: HWND) {
    if crate::elevation::elevated() {
        accept_files(window);
        return;
    }
    // SAFETY: ole32 exports with their documented signatures; OLE stays
    // initialized on this UI thread for the process lifetime.
    unsafe {
        let module = LoadLibraryW(w!("ole32.dll"));
        if module.is_null() {
            return;
        }
        let find = |name: &core::ffi::CStr| GetProcAddress(module, name.as_ptr().cast());
        let (Some(initialize), Some(register), Some(create), Some(release_medium)) = (
            find(c"OleInitialize"),
            find(c"RegisterDragDrop"),
            find(c"CoCreateInstance"),
            find(c"ReleaseStgMedium"),
        ) else {
            return;
        };
        let initialize: OleInitialize = core::mem::transmute(initialize);
        let register: RegisterDragDrop = core::mem::transmute(register);
        let create: CoCreateInstance = core::mem::transmute(create);
        let release_medium: ReleaseStgMedium = core::mem::transmute(release_medium);
        // S_FALSE: OLE was already initialized on this thread.
        if initialize(ptr::null_mut()) < 0 {
            crate::debug("Voyager7: OLE is unavailable; drops are off\n");
            return;
        }
        let mut helper = ptr::null_mut();
        if create(
            &CLSID_DRAG_DROP_HELPER,
            ptr::null_mut(),
            1,
            &IID_DROP_TARGET_HELPER,
            &raw mut helper,
        ) < 0
        {
            helper = ptr::null_mut();
        }
        let target = Box::into_raw(Box::new(Target {
            vtable: &raw const VTABLE,
            references: AtomicU32::new(1),
            window,
            helper,
            release_medium,
            data: Cell::new(ptr::null_mut()),
            accepted: Cell::new(None),
        }));
        if register(window, target.cast()) < 0 {
            crate::debug("Voyager7: RegisterDragDrop failed; drops are off\n");
        }
        // OLE holds its own reference while registered.
        release(target);
    }
}
/// Let Explorer's `WM_DROPFILES` through to an elevated window.
fn accept_files(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW};
    // SAFETY: A live window of this thread; scalar arguments.
    unsafe {
        for message in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
            ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, ptr::null_mut());
        }
        windows_sys::Win32::UI::Shell::DragAcceptFiles(window, 1);
    }
}
/// `WM_DROPFILES` on an elevated window: queue its files.
pub(crate) fn dropped_files(window: HWND, drop: HDROP) {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: The HDROP the message carries, finished exactly once.
    let paths = unsafe {
        windows_sys::Win32::UI::Shell::DragQueryPoint(drop, &raw mut point);
        let paths = files(drop);
        windows_sys::Win32::UI::Shell::DragFinish(drop);
        paths
    };
    if !paths.is_empty() {
        queue(window, (point.x, point.y), DropContent::Paths(paths));
    }
}
/// Stop accepting drops on `window` (before it is destroyed) and forget
/// the one waiting for it.
pub(crate) fn revoke(window: HWND) {
    // SAFETY: ole32's export with its documented signature, on the thread
    // that registered `window`; revoking an unregistered window is harmless.
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(w!("ole32.dll"));
        if !module.is_null()
            && let Some(revoke) = GetProcAddress(module, c"RevokeDragDrop".as_ptr().cast())
        {
            let revoke: RevokeDragDrop = core::mem::transmute(revoke);
            revoke(window);
        }
    }
    let _ = take(window);
}
