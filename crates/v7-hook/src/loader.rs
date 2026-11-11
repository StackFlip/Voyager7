//! Loader-lock experiment.
#![cfg_attr(not(feature = "loader-experiment"), allow(dead_code))]
use core::{
    ffi::c_void,
    sync::atomic::{AtomicU32, AtomicUsize, Ordering},
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

#[repr(C)]
struct Loaded {
    flags: u32,
    full_name: *const c_void,
    base_name: *const c_void,
    base: *mut u8,
    size: u32,
}
static NOTIFICATIONS: AtomicU32 = AtomicU32::new(0);
static UNBOUND: AtomicU32 = AtomicU32::new(0);
static BOUND: AtomicU32 = AtomicU32::new(0);
static PROTECTION: AtomicU32 = AtomicU32::new(0);
static WRITER: AtomicUsize = AtomicUsize::new(0);
type Register = unsafe extern "system" fn(
    u32,
    unsafe extern "system" fn(u32, *const Loaded, *mut c_void),
    *mut c_void,
    *mut *mut c_void,
) -> i32;

pub fn register() -> bool {
    // SAFETY: Resolve documented native registration and the original API before callback execution.
    unsafe {
        let kernel = GetModuleHandleW(windows_sys::w!("kernel32.dll"));
        WRITER.store(
            GetProcAddress(kernel, c"WriteConsoleW".as_ptr().cast())
                .map_or(0, |f| f as *const () as usize),
            Ordering::Relaxed,
        );
        let native = GetModuleHandleW(windows_sys::w!("ntdll.dll"));
        let Some(function) = GetProcAddress(native, c"LdrRegisterDllNotification".as_ptr().cast())
        else {
            return false;
        };
        let register: Register = core::mem::transmute(function);
        let mut cookie = core::ptr::null_mut();
        register(0, notified, core::ptr::null_mut(), &raw mut cookie) >= 0
    }
}
unsafe extern "system" fn notified(reason: u32, information: *const Loaded, _: *mut c_void) {
    if reason != 1 || information.is_null() {
        return;
    }
    NOTIFICATIONS.fetch_add(1, Ordering::Relaxed);
    // SAFETY: The loader supplies a mapped PE image valid during its synchronous notification.
    unsafe {
        inspect(&*information);
    }
}
unsafe fn inspect(module: &Loaded) {
    // SAFETY: All offsets are bounded against the loader's image size before dereferencing.
    unsafe {
        let size = module.size as usize;
        if size < 256 {
            return;
        }
        let pe = module.base.add(60).cast::<u32>().read_unaligned() as usize;
        if pe > size - 152 {
            return;
        }
        let rva = module.base.add(pe + 144).cast::<u32>().read_unaligned() as usize;
        if rva == 0 {
            return;
        }
        for index in 0..4096 {
            let descriptor = rva + index * 20;
            if descriptor > size - 20 {
                return;
            }
            let names = module.base.add(descriptor).cast::<u32>().read_unaligned() as usize;
            let slots = module
                .base
                .add(descriptor + 16)
                .cast::<u32>()
                .read_unaligned() as usize;
            if names == 0 || slots == 0 {
                return;
            }
            inspect_thunks(module, names, slots);
        }
    }
}
unsafe fn inspect_thunks(module: &Loaded, names: usize, slots: usize) {
    // SAFETY: The loader's import tables remain mapped for this notification; every access is bounded.
    unsafe {
        let size = module.size as usize;
        for index in 0..65536 {
            let name_offset = names + index * 8;
            let slot_offset = slots + index * 8;
            if name_offset > size - 8 || slot_offset > size - 8 {
                return;
            }
            let name = module.base.add(name_offset).cast::<u64>().read_unaligned();
            if name == 0 {
                return;
            }
            let current = module
                .base
                .add(slot_offset)
                .cast::<usize>()
                .read_unaligned();
            if current == WRITER.load(Ordering::Relaxed) {
                BOUND.fetch_add(1, Ordering::Relaxed);
                #[cfg(feature = "loader-experiment")]
                patch_writer(module.base.add(slot_offset));
            } else if u64::try_from(current).ok() == Some(name) {
                UNBOUND.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Observations collected without calling foreign code inside the notification.
#[unsafe(no_mangle)]
pub extern "system" fn Voyager7LoaderObservations() -> u64 {
    (u64::from(NOTIFICATIONS.load(Ordering::Relaxed)) << 40)
        | (u64::from(BOUND.load(Ordering::Relaxed)) << 20)
        | u64::from(UNBOUND.load(Ordering::Relaxed))
}

/// Guest-only experiment: this foreign call violates the notification callback's documented
/// restriction, so it is deliberately excluded from ordinary and packaged artifacts.
#[cfg(feature = "loader-experiment")]
unsafe fn patch_writer(slot: *mut u8) {
    // SAFETY: The loader supplied a live, bounded IAT slot. This controlled experiment runs
    // only in our disposable probe process, with kernel32 already resident and resolved.
    unsafe {
        let mut previous = 0;
        if windows_sys::Win32::System::Memory::VirtualProtect(slot.cast(), 8, 4, &raw mut previous)
            != 0
        {
            PROTECTION.store(previous, Ordering::Relaxed);
            slot.cast::<usize>()
                .write_unaligned(crate::interception::replacement(b"WriteConsoleW"));
            let mut ignored = 0;
            windows_sys::Win32::System::Memory::VirtualProtect(
                slot.cast(),
                8,
                previous,
                &raw mut ignored,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Voyager7LoaderProtection() -> u32 {
    PROTECTION.load(Ordering::Relaxed)
}
