//! Import-table patching: install, rescans after a library load, and removal.
//!
//! A slot is replaced only when it holds one of the original addresses
//! (kernel32's or kernelbase's export), with a compare-exchange, and recorded
//! so that removal puts back exactly what was there. Patching runs under
//! `LOCK`; a replacement called on a thread that holds the loader lock only
//! ever *tries* the lock, so it can never wait for a patcher.
use core::{
    cell::UnsafeCell,
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{self, null_mut},
    sync::atomic::{AtomicU32, AtomicUsize, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::HMODULE,
        System::{
            Diagnostics::Debug::ReadProcessMemory,
            LibraryLoader::{
                FreeLibraryAndExitThread, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW, GetModuleHandleW,
                GetProcAddress,
            },
            Memory::{PAGE_READWRITE, VirtualProtect},
            ProcessStatus::{K32EnumProcessModules, K32GetModuleInformation, MODULEINFO},
            Threading::{
                AcquireSRWLockExclusive, GetCurrentProcess, ReleaseSRWLockExclusive, SRWLOCK,
                Sleep, TryAcquireSRWLockExclusive,
            },
        },
    },
    core::{PCSTR, PCWSTR, w},
};

/// Hook off (not installed or removed), or on.
const OFF: u32 = 0;
const ON: u32 = 1;
static STATE: AtomicU32 = AtomicU32::new(OFF);
/// Calls currently inside a replacement.
static INFLIGHT: AtomicU32 = AtomicU32::new(0);

/// A replacement in progress; removal waits until none is left.
pub struct Inside;
impl Inside {
    pub fn enter() -> Self {
        INFLIGHT.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for Inside {
    fn drop(&mut self) {
        INFLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}
pub fn on() -> bool {
    STATE.load(Ordering::Acquire) == ON
}

/// The replaced APIs, in [`REPLACEMENTS`] order.
pub const CREATE_PROCESS_W: usize = 0;
pub const CREATE_PROCESS_A: usize = 1;
pub const LOAD_LIBRARY_W: usize = 2;
pub const LOAD_LIBRARY_A: usize = 3;
pub const LOAD_LIBRARY_EX_W: usize = 4;
pub const LOAD_LIBRARY_EX_A: usize = 5;
const APIS: usize = 6;
const NAMES: [&[u8]; APIS] = [
    b"CreateProcessW\0",
    b"CreateProcessA\0",
    b"LoadLibraryW\0",
    b"LoadLibraryA\0",
    b"LoadLibraryExW\0",
    b"LoadLibraryExA\0",
];
fn replacements() -> [usize; APIS] {
    [
        crate::start::create_process_w as *const () as usize,
        crate::start::create_process_a as *const () as usize,
        load_library_w as *const () as usize,
        load_library_a as *const () as usize,
        load_library_ex_w as *const () as usize,
        load_library_ex_a as *const () as usize,
    ]
}
/// The address each replacement calls: kernelbase's export where it has one
/// (Windows 8 and later), else kernel32's.
static ORIGINAL: [AtomicUsize; APIS] = [const { AtomicUsize::new(0) }; APIS];
/// Both exports of each API, the values a slot may hold: kernel32, kernelbase.
static ALIASES: [[AtomicUsize; 2]; APIS] = [const { [const { AtomicUsize::new(0) }; 2] }; APIS];

pub fn original(api: usize) -> usize {
    ORIGINAL.get(api).map_or(0, |a| a.load(Ordering::Acquire))
}

/// State only the `LOCK` holder touches.
struct Patches {
    /// (slot address, original value, replacement)
    slots: [(usize, usize, usize); 1024],
    count: usize,
    /// Module bases already scanned.
    modules: [usize; 1024],
    scanned: usize,
}
struct Locked(UnsafeCell<SRWLOCK>, UnsafeCell<Patches>);
// SAFETY: `Patches` is only accessed while the SRW lock is held exclusively.
unsafe impl Sync for Locked {}
static LOCK: Locked = Locked(
    UnsafeCell::new(SRWLOCK { Ptr: null_mut() }),
    UnsafeCell::new(Patches {
        slots: [(0, 0, 0); 1024],
        count: 0,
        modules: [0; 1024],
        scanned: 0,
    }),
);

struct Held(bool);
impl Held {
    fn wait() -> Self {
        // SAFETY: A static SRW lock, released in Drop on this thread.
        unsafe { AcquireSRWLockExclusive(LOCK.0.get()) };
        Self(true)
    }
    fn attempt() -> Self {
        // SAFETY: As above; a failed attempt holds nothing.
        Self(unsafe { TryAcquireSRWLockExclusive(LOCK.0.get()) })
    }
    fn patches(&mut self) -> Option<&mut Patches> {
        // SAFETY: Exclusive access while the lock is held by this guard.
        self.0.then(|| unsafe { &mut *LOCK.1.get() })
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Acquired by this guard on this thread.
            unsafe { ReleaseSRWLockExclusive(LOCK.0.get()) };
        }
    }
}

/// The configuration, written once before the hook turns on.
struct Shared(UnsafeCell<v7_defterm::Config>);
// SAFETY: Written only by the first `install`, before `STATE` becomes `ON`
// (release); read only after observing `ON` (acquire).
unsafe impl Sync for Shared {}
static CONFIG: Shared = Shared(UnsafeCell::new(v7_defterm::Config {
    version: 0,
    exe: [0; 520],
    arguments: [0; 1024],
    exclude: [0; 1024],
}));
pub fn config() -> &'static v7_defterm::Config {
    // SAFETY: See `Shared`.
    unsafe { &*CONFIG.0.get() }
}

fn resolve() -> bool {
    for (library, which) in [(w!("kernel32.dll"), 0), (w!("kernelbase.dll"), 1)] {
        // SAFETY: Both are loaded in every Win32 process; no reference taken.
        let module = unsafe { GetModuleHandleW(library) };
        if module.is_null() {
            continue;
        }
        for (aliases, name) in ALIASES.iter().zip(NAMES) {
            // SAFETY: NUL-terminated export name.
            let address =
                unsafe { GetProcAddress(module, name.as_ptr()) }.map_or(0, |f| f as usize);
            if let Some(alias) = aliases.get(which) {
                alias.store(address, Ordering::Release);
            }
        }
    }
    for (original, aliases) in ORIGINAL.iter().zip(&ALIASES) {
        let [kernel32, kernelbase] = aliases.each_ref().map(|a| a.load(Ordering::Acquire));
        original.store(
            if kernelbase != 0 {
                kernelbase
            } else {
                kernel32
            },
            Ordering::Release,
        );
    }
    ORIGINAL.iter().all(|o| o.load(Ordering::Acquire) != 0)
}

pub unsafe fn install(config: *const v7_defterm::Config) -> u32 {
    if config.is_null() {
        return 0x8000_0057;
    }
    // SAFETY: Caller contract: readable for the call.
    let config = unsafe { ptr::read_unaligned(config) };
    if config.version != v7_defterm::Config::VERSION {
        return 0x8000_0001;
    }
    let mut held = Held::wait();
    if !on() {
        if !resolve() {
            return 0x8000_007f;
        }
        // SAFETY: The hook is off, so no replacement reads the configuration.
        unsafe { *CONFIG.0.get() = config };
        STATE.store(ON, Ordering::Release);
    }
    let Some(patches) = held.patches() else {
        return 0x8000_0005;
    };
    let before = patches.count;
    scan(patches);
    u32::try_from(patches.count - before).unwrap_or(u32::MAX)
}

/// Patch every loaded module not scanned yet. Never this DLL.
fn scan(patches: &mut Patches) {
    let mut modules = [null_mut::<c_void>(); 1024];
    let mut needed = 0;
    // SAFETY: Bounded output array; reads this process's loader list.
    let listed = unsafe {
        K32EnumProcessModules(
            GetCurrentProcess(),
            modules.as_mut_ptr(),
            u32::try_from(size_of_val(&modules)).unwrap_or(0),
            &raw mut needed,
        )
    } != 0;
    if !listed {
        return;
    }
    let own = own_module() as usize;
    let count = (needed as usize / size_of::<HMODULE>()).min(modules.len());
    for &module in modules.iter().take(count) {
        let base = module as usize;
        let scanned = patches.modules.get(..patches.scanned).unwrap_or_default();
        if base == own || scanned.contains(&base) {
            continue;
        }
        if let Some(slot) = patches.modules.get_mut(patches.scanned) {
            *slot = base;
            patches.scanned += 1;
        }
        patch_module(patches, module);
    }
}

/// Reads a module through `ReadProcessMemory`, so an unreadable page fails
/// the read instead of faulting.
struct Mapped {
    base: usize,
    size: usize,
}
impl v7_hook::imports::Image for Mapped {
    fn copy(&mut self, offset: usize, output: &mut [u8]) -> Result<(), v7_hook::imports::Error> {
        read(self.base.wrapping_add(offset), output).ok_or(v7_hook::imports::Error::InvalidImage)
    }
    fn len(&self) -> usize {
        self.size
    }
}
fn read(address: usize, output: &mut [u8]) -> Option<()> {
    let mut count = 0;
    // SAFETY: Local writable buffer; the kernel validates the source range.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            output.as_mut_ptr().cast(),
            output.len(),
            &raw mut count,
        )
    } != 0;
    (ok && count == output.len()).then_some(())
}

fn patch_module(patches: &mut Patches, module: HMODULE) {
    // SAFETY: MODULEINFO is plain data; the query fills it.
    let mut info: MODULEINFO = unsafe { zeroed() };
    // SAFETY: Live module of this process; writable output.
    if unsafe {
        K32GetModuleInformation(
            GetCurrentProcess(),
            module,
            &raw mut info,
            u32::try_from(size_of::<MODULEINFO>()).unwrap_or(0),
        )
    } == 0
    {
        return;
    }
    let base = module as usize;
    let mut image = Mapped {
        base,
        size: info.SizeOfImage as usize,
    };
    let replacements = replacements();
    let _ = v7_hook::imports::visit(&mut image, |_, slot| {
        let address = base.wrapping_add(slot);
        let mut value = [0; 8];
        if read(address, &mut value).is_none() {
            return;
        }
        let value = usize::from_le_bytes(value);
        let api = ALIASES.iter().position(|aliases| {
            value != 0 && aliases.iter().any(|a| a.load(Ordering::Acquire) == value)
        });
        if let Some(&replacement) = api.and_then(|api| replacements.get(api)) {
            replace(patches, address, value, replacement);
        }
    });
}

/// Write `new` into the slot at `address` if it still holds `old`.
fn exchange(address: usize, old: usize, new: usize) -> bool {
    if !address.is_multiple_of(8) {
        return false;
    }
    let mut previous = 0;
    // SAFETY: An import slot of a loaded module: 8 bytes, made writable for
    // the exchange and restored after.
    unsafe {
        if VirtualProtect(
            address as *const c_void,
            8,
            PAGE_READWRITE,
            &raw mut previous,
        ) == 0
        {
            return false;
        }
        let exchanged = (*(address as *const AtomicUsize))
            .compare_exchange(old, new, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        VirtualProtect(address as *const c_void, 8, previous, &raw mut previous);
        exchanged
    }
}

fn replace(patches: &mut Patches, address: usize, old: usize, new: usize) {
    if patches.count >= patches.slots.len() {
        return;
    }
    if exchange(address, old, new)
        && let Some(entry) = patches.slots.get_mut(patches.count)
    {
        *entry = (address, old, new);
        patches.count += 1;
    }
}

fn own_module() -> HMODULE {
    let mut module = null_mut();
    // SAFETY: An address inside this DLL; no reference count is taken.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            (&raw const STATE).cast(),
            &raw mut module,
        );
    }
    module
}

pub unsafe fn remove() -> u32 {
    STATE.store(OFF, Ordering::Release);
    let mut kept = false;
    {
        let mut held = Held::wait();
        if let Some(patches) = held.patches() {
            for &(address, old, new) in patches.slots.iter().take(patches.count) {
                kept |= !exchange(address, new, old);
            }
            patches.count = 0;
            patches.scanned = 0;
        }
    }
    // A thread may have read a slot just before it was restored: give it
    // time to enter, then wait until every call has left.
    // SAFETY: Plain sleeps on this remote thread.
    unsafe { Sleep(50) };
    let mut waited = 0;
    while INFLIGHT.load(Ordering::SeqCst) != 0 && waited < 5000 {
        // SAFETY: As above.
        unsafe { Sleep(10) };
        waited += 10;
    }
    if kept || INFLIGHT.load(Ordering::SeqCst) != 0 {
        return 2;
    }
    // SAFETY: As above.
    unsafe { Sleep(500) };
    // SAFETY: No slot points here any more and no call is inside; this thread
    // was started for this call and ends in the unload.
    unsafe { FreeLibraryAndExitThread(own_module(), 0) }
}

/// After a library load: patch the modules it brought in, unless another
/// thread is patching right now (its scan may already cover them; the next
/// load scans again).
fn loaded(module: HMODULE) -> HMODULE {
    if !module.is_null() && on() {
        let mut held = Held::attempt();
        if let Some(patches) = held.patches() {
            scan(patches);
        }
    }
    module
}

type LoadW = unsafe extern "system" fn(PCWSTR) -> HMODULE;
type LoadA = unsafe extern "system" fn(PCSTR) -> HMODULE;
type LoadExW = unsafe extern "system" fn(PCWSTR, *mut c_void, u32) -> HMODULE;
type LoadExA = unsafe extern "system" fn(PCSTR, *mut c_void, u32) -> HMODULE;

/// The original of `api` as a function of type `F`.
/// # Safety
/// `F` must be the API's exact signature, and the original resolved.
pub unsafe fn function<F: Copy>(api: usize) -> F {
    let address = original(api);
    // SAFETY: Caller contract; `install` resolves every original before any
    // slot points at a replacement.
    unsafe { core::mem::transmute_copy::<usize, F>(&address) }
}

unsafe extern "system" fn load_library_w(name: PCWSTR) -> HMODULE {
    let _inside = Inside::enter();
    // SAFETY: Same signature; arguments forwarded unchanged.
    loaded(unsafe { function::<LoadW>(LOAD_LIBRARY_W)(name) })
}
unsafe extern "system" fn load_library_a(name: PCSTR) -> HMODULE {
    let _inside = Inside::enter();
    // SAFETY: Same signature; arguments forwarded unchanged.
    loaded(unsafe { function::<LoadA>(LOAD_LIBRARY_A)(name) })
}
unsafe extern "system" fn load_library_ex_w(name: PCWSTR, file: *mut c_void, f: u32) -> HMODULE {
    let _inside = Inside::enter();
    // SAFETY: Same signature; arguments forwarded unchanged.
    loaded(unsafe { function::<LoadExW>(LOAD_LIBRARY_EX_W)(name, file, f) })
}
unsafe extern "system" fn load_library_ex_a(name: PCSTR, file: *mut c_void, f: u32) -> HMODULE {
    let _inside = Inside::enter();
    // SAFETY: Same signature; arguments forwarded unchanged.
    loaded(unsafe { function::<LoadExA>(LOAD_LIBRARY_EX_A)(name, file, f) })
}
