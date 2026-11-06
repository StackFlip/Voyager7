//! Synchronous application clipboard mediation through the public C effects API.
use crate::{Error, Terminal, check, ffi};
use alloc::{boxed::Box, vec::Vec};
use core::{ffi::c_void, ptr};
/// Platform policy and clipboard operations; called only on the terminal's thread.
pub trait Clipboard: core::fmt::Debug {
    fn write(&mut self, text: &[u8]) -> bool;
    fn read(&mut self) -> Option<Vec<u8>>;
}
#[repr(C)]
struct Content {
    mime: ffi::StringView,
    data: ffi::StringView,
}
#[repr(C)]
struct WriteRequest {
    size: usize,
    location: u32,
    contents: *const Content,
    count: usize,
    name: ffi::StringView,
    granted: bool,
    can_remember: bool,
    context: *const c_void,
    reply: unsafe extern "C" fn(*const WriteRequest, *const WriteReply),
}
#[repr(C)]
struct WriteReply {
    size: usize,
    result: u32,
    remember: bool,
}
#[repr(C)]
struct ReadRequest {
    size: usize,
    location: u32,
    mimes: *const ffi::StringView,
    count: usize,
    list: bool,
    name: ffi::StringView,
    granted: bool,
    can_remember: bool,
    context: *const c_void,
    reply: unsafe extern "C" fn(*const ReadRequest, *const ReadReply),
}
#[repr(C)]
struct ReadReply {
    size: usize,
    result: u32,
    contents: *const Content,
    count: usize,
    available: *const ffi::StringView,
    available_count: usize,
    remember: bool,
}
impl Terminal {
    /// Install application clipboard policy and the OSC 5522 transaction limit.
    /// # Errors
    /// Returns a C API configuration error.
    pub fn clipboard(&mut self, handler: Box<dyn Clipboard>, limit: usize) -> Result<(), Error> {
        self.replies.clipboard = Some(handler);
        // SAFETY: Callbacks and userdata remain valid until terminal destruction.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                26,
                write as *const c_void,
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                38,
                read as *const c_void,
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                39,
                ptr::from_ref(&limit).cast(),
            ))
        }
    }
}
unsafe extern "C" fn write(
    _terminal: *mut c_void,
    userdata: *mut c_void,
    request: *const WriteRequest,
) {
    // SAFETY: Public callback supplies a live request and our boxed userdata.
    let request = unsafe { &*request };
    if request.size < size_of::<WriteRequest>() || request.location != 0 {
        return;
    }
    let text = if request.count == 0 {
        &[]
    } else {
        if request.count != 1 || request.contents.is_null() {
            return;
        }
        // SAFETY: Nonzero count supplies a borrowed content array.
        let content = unsafe { &*request.contents };
        // SAFETY: MIME and data views are borrowed for the callback's duration.
        let mime = unsafe { view(&content.mime) };
        if mime != b"text/plain" && !mime.starts_with(b"text/plain;") {
            return;
        }
        // SAFETY: Same content lifetime as the request.
        unsafe { view(&content.data) }
    };
    // SAFETY: Only the handler field is borrowed; no borrow survives the reply call.
    let allowed = unsafe { &mut (*userdata.cast::<crate::Replies>()).clipboard }
        .as_mut()
        .is_some_and(|handler| handler.write(text));
    let reply = WriteReply {
        size: size_of::<WriteReply>(),
        result: u32::from(!allowed),
        remember: false,
    };
    // SAFETY: Synchronous reply uses live request and reply values, exactly once.
    unsafe {
        (request.reply)(request, &raw const reply);
    }
}
unsafe extern "C" fn read(
    _terminal: *mut c_void,
    userdata: *mut c_void,
    request: *const ReadRequest,
) {
    // SAFETY: Public callback supplies a live request and our boxed userdata.
    let request = unsafe { &*request };
    if request.size < size_of::<ReadRequest>() || request.location != 0 {
        return;
    }
    // SAFETY: Handler borrow ends before reply re-enters the terminal's write callback.
    let Some(bytes) = unsafe { &mut (*userdata.cast::<crate::Replies>()).clipboard }
        .as_mut()
        .and_then(|handler| handler.read())
    else {
        return;
    };
    // SAFETY: Boxed userdata is live; this borrow ends before the synchronous reply.
    if !reserve_response(
        unsafe { &mut *userdata.cast::<crate::Replies>() },
        bytes.len(),
    ) {
        return;
    }
    let mime = ffi::StringView {
        pointer: b"text/plain".as_ptr(),
        len: 10,
    };
    let content = Content {
        mime,
        data: ffi::StringView {
            pointer: bytes.as_ptr(),
            len: bytes.len(),
        },
    };
    let reply = ReadReply {
        size: size_of::<ReadReply>(),
        result: 0,
        contents: &raw const content,
        count: 1,
        available: &raw const content.mime,
        available_count: 1,
        remember: false,
    };
    // SAFETY: All borrowed response data lives until the synchronous reply returns.
    unsafe {
        (*userdata.cast::<crate::Replies>()).clipboard_response = true;
        (request.reply)(request, &raw const reply);
        (*userdata.cast::<crate::Replies>()).clipboard_response = false;
    }
}
unsafe fn view(value: &ffi::StringView) -> &[u8] {
    if value.len == 0 {
        return &[];
    }
    // SAFETY: Caller supplies a borrowed C string view valid for its advertised length.
    unsafe { core::slice::from_raw_parts(value.pointer, value.len) }
}

// Base64 expands by 4/3; two bytes per input byte leave room for chunk framing.
// The extra 256 bytes cover the pinned text/plain protocol headers and MIME list.
fn reserve_response(replies: &mut crate::Replies, text_bytes: usize) -> bool {
    let Some(required) = text_bytes
        .checked_mul(2)
        .and_then(|n| n.checked_add(256))
        .and_then(|n| n.checked_add(replies.count))
    else {
        return false;
    };
    if required > replies.bytes.len() {
        if replies
            .bytes
            .try_reserve_exact(required - replies.bytes.len())
            .is_err()
        {
            return false;
        }
        replies.bytes.resize(required, 0);
    }
    true
}
