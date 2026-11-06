//! Opt-in memory census. Values are bytes, not resident working-set estimates.
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapLock, HeapUnlock, HeapWalk, MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE,
    MEMORY_BASIC_INFORMATION, PROCESS_HEAP_ENTRY, VirtualQuery,
};
/// Requested Rust bytes, heap busy/free bytes, committed private/mapped/image regions.
/// Heap busy includes runtime allocations on the process heap, not just Rust.
#[must_use]
pub fn census() -> [u64; 7] {
    let mut result = [crate::allocation_bytes(), 0, 0, 0, 0, 0, 0];
    // SAFETY: No allocations occur while the process heap is locked. HeapWalk owns
    // no pointers after unlock; VirtualQuery only reads initialized descriptors.
    unsafe {
        let heap = GetProcessHeap();
        if HeapLock(heap) != 0 {
            let mut entry = PROCESS_HEAP_ENTRY::default();
            while HeapWalk(heap, &raw mut entry) != 0 {
                result[6] += u64::from(entry.cbOverhead);
                if entry.wFlags & 4 != 0 {
                    result[1] += u64::from(entry.cbData);
                } else if entry.wFlags == 0 {
                    result[2] += u64::from(entry.cbData);
                }
            }
            HeapUnlock(heap);
        }
        let mut address = 0_usize;
        loop {
            let mut region = MEMORY_BASIC_INFORMATION::default();
            if VirtualQuery(address as *const _, &raw mut region, size_of_val(&region)) == 0 {
                break;
            }
            if region.State == MEM_COMMIT {
                let slot = match region.Type {
                    MEM_PRIVATE => Some(3),
                    MEM_MAPPED => Some(4),
                    MEM_IMAGE => Some(5),
                    _ => None,
                };
                if let Some(value) = slot.and_then(|slot| result.get_mut(slot)) {
                    *value += region.RegionSize as u64;
                }
            }
            let Some(next) = (region.BaseAddress as usize).checked_add(region.RegionSize) else {
                break;
            };
            if next <= address {
                break;
            }
            address = next;
        }
    }
    result
}
