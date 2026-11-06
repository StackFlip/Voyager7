use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use core::sync::atomic::{AtomicU64, Ordering};
static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
pub fn allocation_bytes() -> u64 {
    LIVE_BYTES.load(Ordering::Relaxed)
}
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
pub fn allocation_count() -> u64 {
    ALLOCATIONS.load(Ordering::Relaxed)
}
use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HeapFree, HeapReAlloc};

// The Windows x64 heap guarantees 16-byte alignment. Larger alignments carry
// the original heap pointer immediately before the aligned allocation.
const HEAP_ALIGNMENT: usize = 16;
struct ProcessHeap;

#[global_allocator]
static HEAP: ProcessHeap = ProcessHeap;

// SAFETY: All allocations use the process heap; over-aligned pointers retain
// their heap base, and deallocation/reallocation recover it with the same layout.
unsafe impl GlobalAlloc for ProcessHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Forward the GlobalAlloc contract unchanged.
        let result = unsafe { Self::raw_alloc(layout) };
        if !result.is_null() {
            LIVE_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        result
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE_BYTES.fetch_sub(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: Forward the GlobalAlloc contract unchanged.
        unsafe {
            Self::raw_dealloc(pointer, layout);
        }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: Forward the GlobalAlloc contract unchanged.
        let result = unsafe { Self::raw_realloc(pointer, layout, size) };
        if !result.is_null() {
            LIVE_BYTES.fetch_add(size as u64, Ordering::Relaxed);
            LIVE_BYTES.fetch_sub(layout.size() as u64, Ordering::Relaxed);
        }
        result
    }
}
impl ProcessHeap {
    unsafe fn raw_alloc(layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        if layout.align() <= HEAP_ALIGNMENT {
            // SAFETY: The process heap is valid for the process lifetime.
            return unsafe { HeapAlloc(GetProcessHeap(), 0, layout.size().max(1)).cast() };
        }
        let Some(size) = layout.size().checked_add(layout.align()) else {
            return ptr::null_mut();
        };
        // SAFETY: The process heap is valid; the extra alignment bytes include the header.
        let base: *mut u8 = unsafe { HeapAlloc(GetProcessHeap(), 0, size).cast() };
        if base.is_null() {
            return base;
        }
        let offset = layout.align() - (base.addr() & (layout.align() - 1));
        // SAFETY: offset is at least pointer-size because the heap is 16-byte aligned,
        // and at most layout.align(); the header and payload fit in the allocation.
        unsafe {
            let aligned = base.add(offset);
            ptr::copy_nonoverlapping(
                (&raw const base).cast::<u8>(),
                aligned.sub(size_of::<*mut u8>()),
                size_of::<*mut u8>(),
            );
            aligned
        }
    }

    unsafe fn raw_dealloc(pointer: *mut u8, layout: Layout) {
        let base = if layout.align() <= HEAP_ALIGNMENT {
            pointer
        } else {
            // SAFETY: GlobalAlloc's caller supplies a pointer and its original layout.
            unsafe {
                let mut base = ptr::null_mut::<u8>();
                ptr::copy_nonoverlapping(
                    pointer.sub(size_of::<*mut u8>()),
                    (&raw mut base).cast::<u8>(),
                    size_of::<*mut u8>(),
                );
                base
            }
        };
        // SAFETY: base is the live HeapAlloc pointer belonging to this process heap.
        unsafe { HeapFree(GetProcessHeap(), 0, base.cast()) };
    }

    unsafe fn raw_realloc(pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        if layout.align() <= HEAP_ALIGNMENT {
            // SAFETY: pointer is a live allocation on the process heap, aligned to 16.
            return unsafe { HeapReAlloc(GetProcessHeap(), 0, pointer.cast(), size).cast() };
        }
        let Ok(next_layout) = Layout::from_size_align(size, layout.align()) else {
            return ptr::null_mut();
        };
        // SAFETY: next_layout is valid; failure must leave the original allocation live.
        let next = unsafe { Self::raw_alloc(next_layout) };
        if !next.is_null() {
            // SAFETY: Both allocations are live, disjoint, and cover the copy length.
            unsafe {
                ptr::copy_nonoverlapping(pointer, next, layout.size().min(size));
                Self::raw_dealloc(pointer, layout);
            }
        }
        next
    }
}

pub(crate) fn smoke_check() {
    extern crate alloc;
    #[repr(align(4096))]
    struct Aligned([u8; 4096]);
    let mut aligned = alloc::vec::Vec::with_capacity(1);
    aligned.push(Aligned([37; 4096]));
    aligned.reserve_exact(2);
    assert_eq!(aligned.as_ptr().addr() % 4096, 0);
    assert!(
        aligned
            .first()
            .is_some_and(|value| value.0.iter().all(|byte| *byte == 37))
    );
    let mut bytes = alloc::vec![19_u8; 17];
    bytes.reserve_exact(100);
    assert!(bytes.iter().all(|byte| *byte == 19));
}
