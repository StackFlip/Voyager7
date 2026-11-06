use core::sync::atomic::{AtomicU64, Ordering};
static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
pub fn allocation_bytes() -> u64 {
    LIVE_BYTES.load(Ordering::Relaxed)
}
use crate::ffi::{Allocator, Vtable};
use core::{alloc::Layout, ffi::c_void, ptr};

pub fn allocator() -> Allocator {
    Allocator {
        context: ptr::null_mut(),
        vtable: &raw const VTABLE,
    }
}
static VTABLE: Vtable = Vtable {
    alloc: allocate,
    resize,
    remap,
    free,
};
fn layout(len: usize, alignment: u8) -> Option<Layout> {
    Layout::from_size_align(len.max(1), 1_usize.checked_shl(u32::from(alignment))?).ok()
}
unsafe extern "C" fn allocate(_: *mut c_void, len: usize, alignment: u8, _: usize) -> *mut u8 {
    let Some(layout) = layout(len, alignment) else {
        return ptr::null_mut();
    };
    // SAFETY: The checked layout is nonzero and the Rust allocator owns the result.
    let result = unsafe { alloc::alloc::alloc(layout) };
    if !result.is_null() {
        LIVE_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
    }
    result
}
unsafe extern "C" fn resize(
    _: *mut c_void,
    _: *mut u8,
    _: usize,
    _: u8,
    _: usize,
    _: usize,
) -> bool {
    // Declining leaves the allocation and its original layout unchanged.
    false
}
unsafe extern "C" fn remap(
    _: *mut c_void,
    memory: *mut u8,
    len: usize,
    alignment: u8,
    next: usize,
    _: usize,
) -> *mut u8 {
    let Some(layout) = layout(len, alignment) else {
        return ptr::null_mut();
    };
    if Layout::from_size_align(next, layout.align()).is_err() || next == 0 {
        return ptr::null_mut();
    }
    // SAFETY: Ghostty supplies the pointer and exact layout from its last allocation.
    let result = unsafe { alloc::alloc::realloc(memory, layout, next) };
    if !result.is_null() {
        LIVE_BYTES.fetch_add(next as u64, Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(layout.size() as u64, Ordering::Relaxed);
    }
    result
}
unsafe extern "C" fn free(_: *mut c_void, memory: *mut u8, len: usize, alignment: u8, _: usize) {
    if let Some(layout) = layout(len, alignment) {
        LIVE_BYTES.fetch_sub(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: Ghostty returns a live pointer with its most recent size and alignment.
        unsafe {
            alloc::alloc::dealloc(memory, layout);
        }
    }
}
