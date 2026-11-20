//! Process-local serialization for handle lifetime and complete intercepted API calls.
use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use v7_hook::{
    initialization::Initialization,
    protocol::{Kind, Notice},
    transport::Endpoint,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    System::Console::{CONSOLE_SCREEN_BUFFER_INFO, GetConsoleMode, GetConsoleScreenBufferInfo},
};

const HANDLES: usize = 256;
#[derive(Clone, Copy)]
pub struct Handle {
    pub value: usize,
    pub buffer: u64,
    access: Access,
    pub vt: bool,
    pub valid: bool,
}
#[derive(Clone, Copy)]
enum Access {
    Other,
    Input,
    ReadOnlyOutput,
    WritableOutput,
}
impl Handle {
    pub fn output(self) -> bool {
        matches!(self.access, Access::ReadOnlyOutput | Access::WritableOutput)
    }
    pub fn input(self) -> bool {
        matches!(self.access, Access::Input)
    }
    pub fn writable(self) -> bool {
        matches!(self.access, Access::WritableOutput)
    }
}
const EMPTY: Handle = Handle {
    value: 0,
    buffer: 0,
    access: Access::Other,
    vt: false,
    valid: false,
};
pub struct Runtime {
    pub endpoint: Option<Endpoint>,
    pub active: bool,
    pub reader_claimed: bool,
    /// This process is a shell whose directory names the tab; resolved at the first claim.
    pub shell: Option<bool>,
    pub configuration: Initialization,
    pub handles: [Handle; HANDLES],
    modes: v7_hook::state::State<HANDLES>,
}
/// The runtime and whether it has been written. An `Option<Runtime>` static would
/// encode `None` in a non-zero niche and ship all of its bytes as initialised image
/// data; uninitialised storage and a flag are zero-fill pages the loader never reads.
struct Shared {
    ready: AtomicBool,
    runtime: UnsafeCell<core::mem::MaybeUninit<Runtime>>,
}
// SAFETY: Access is exclusive under LOCK, including abandonment recovery.
unsafe impl Sync for Shared {}
impl Shared {
    /// # Safety
    /// The caller holds the runtime lock token, or is the single-use installer.
    #[allow(clippy::mut_from_ref)] // The lock token is the exclusivity proof.
    unsafe fn get(&self) -> Option<&mut Runtime> {
        if self.ready.load(Ordering::Acquire) {
            // SAFETY: `ready` is set only after the value is written; see the contract.
            Some(unsafe { (*self.runtime.get()).assume_init_mut() })
        } else {
            None
        }
    }
}
static SHARED: Shared = Shared {
    ready: AtomicBool::new(false),
    runtime: UnsafeCell::new(core::mem::MaybeUninit::uninit()),
};
struct Local(UnsafeCell<Option<crate::local_lock::SharedLock>>);
// SAFETY: Initialization precedes IAT publication; later lock fields are immutable or synchronized internally.
unsafe impl Sync for Local {}
static LOCK: Local = Local(UnsafeCell::new(None));
static METADATA: crate::local_lock::Metadata = crate::local_lock::Metadata::new();
static DISABLED: AtomicBool = AtomicBool::new(false);
static RECOVERED: AtomicU64 = AtomicU64::new(0);

pub unsafe fn install(
    endpoint: Endpoint,
    configuration: &Initialization,
) -> Result<(), v7_hook::transport::Error> {
    let mut prefix = [0; 128];
    let source = configuration
        .names
        .first()
        .ok_or(v7_hook::transport::Error::InvalidName)?;
    let length = source
        .iter()
        .position(|unit| *unit == 0)
        .ok_or(v7_hook::transport::Error::InvalidName)?;
    prefix
        .get_mut(..length)
        .ok_or(v7_hook::transport::Error::InvalidName)?
        .copy_from_slice(
            source
                .get(..length)
                .ok_or(v7_hook::transport::Error::InvalidName)?,
        );
    for (target, unit) in prefix.iter_mut().skip(length).zip("-local-".encode_utf16()) {
        *target = unit;
    }
    // SAFETY: Process identity is stable for this process-lifetime local lock, with a fresh session prefix.
    let pid = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
    for index in 0..8 {
        let nibble = u8::try_from((pid >> ((7 - index) * 4)) & 15).unwrap_or(0);
        *prefix
            .get_mut(length + 7 + index)
            .ok_or(v7_hook::transport::Error::InvalidName)? = u16::from(if nibble < 10 {
            b'0' + nibble
        } else {
            b'a' + nibble - 10
        });
    }
    // The lock waits on its listener together with other handles, which a pseudo
    // handle such as GetCurrentProcess() cannot join (v7_hook::wait_set): every
    // contended call would then skip the hook. This real handle to our own process
    // never signals while the lock is in use, and lives as long as the process.
    // SAFETY: Opening our own process for SYNCHRONIZE has no side effects.
    let own = unsafe {
        windows_sys::Win32::System::Threading::OpenProcess(
            windows_sys::Win32::System::Threading::PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if own.is_null() {
        // SAFETY: LastError is thread-local and was just set by OpenProcess.
        return Err(v7_hook::transport::Error::OperatingSystem(unsafe {
            windows_sys::Win32::Foundation::GetLastError()
        }));
    }
    // SAFETY: Static metadata and the process-lifetime handle outlive this lock.
    let lock =
        match crate::local_lock::SharedLock::new(core::ptr::addr_of!(METADATA), own, &prefix, true)
        {
            Ok(lock) => lock,
            Err(error) => {
                // SAFETY: The handle was opened above and is not shared yet.
                unsafe {
                    windows_sys::Win32::Foundation::CloseHandle(own);
                }
                return Err(error);
            }
        };
    // SAFETY: Initialization is single-use, before any patched function is published.
    unsafe {
        (*SHARED.runtime.get()).write(Runtime {
            endpoint: Some(endpoint),
            active: false,
            reader_claimed: false,
            shell: None,
            configuration: *configuration,
            handles: [EMPTY; HANDLES],
            modes: v7_hook::state::State::new(),
        });
        SHARED.ready.store(true, Ordering::Release);
        *LOCK.0.get() = Some(lock);
    }
    Ok(())
}
pub fn access<T>(action: impl FnOnce(&mut Runtime) -> T) -> Option<T> {
    let started = v7_hook::perf::ticks();
    let (lock, token) = enter()?;
    // SAFETY: enter() owns the process-local token until leave() releases it.
    let result = unsafe { SHARED.get().map(action) };
    #[cfg(feature = "profiling")]
    // SAFETY: The token still protects SHARED; counters are mapped atomics.
    unsafe {
        if let Some(endpoint) = SHARED.get().and_then(|r| r.endpoint.as_ref()) {
            endpoint.profile_add(v7_hook::perf::ACCESS_CALLS, 1);
            endpoint.profile_add(
                v7_hook::perf::ACCESS_TICKS,
                v7_hook::perf::ticks().saturating_sub(started),
            );
        }
    }
    #[cfg(not(feature = "profiling"))]
    let _ = started;
    leave(lock, token);
    result
}
// Keep the synchronization transaction shared by every intercepted API. Inlining
// it into each closure inflated the injected image without accelerating the OS calls.
#[inline(never)]
fn enter() -> Option<(&'static crate::local_lock::SharedLock, u64)> {
    if DISABLED.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: LOCK is immutable after initialization and internally synchronized.
    let lock = unsafe { (&*LOCK.0.get()).as_ref()? };
    // SAFETY: Preserve caller error state across synchronization operations.
    let saved = unsafe { GetLastError() };
    let contentions = lock.contentions();
    let Ok(token) = lock
        .try_acquire()
        .and_then(|ready| ready.map_or_else(|| lock.acquire(), Ok))
    else {
        unsafe {
            SetLastError(saved);
        }
        return None;
    };
    let recoveries = lock.recoveries();
    if DISABLED.load(Ordering::Acquire) || recoveries != RECOVERED.load(Ordering::Relaxed) {
        // A killed owner may have interrupted a Rust mutation. Never inspect or
        // drop that state; disable observation and let the scraper reconcile.
        RECOVERED.store(recoveries, Ordering::Relaxed);
        DISABLED.store(true, Ordering::Release);
        let _ = lock.release(token);
        unsafe {
            SetLastError(saved);
        }
        return None;
    }
    // SAFETY: The token exclusively protects every reference into SHARED.
    unsafe {
        if let Some(runtime) = SHARED.get()
            && let Some(endpoint) = runtime.endpoint.as_ref()
        {
            endpoint.profile_add(
                v7_hook::perf::LOCAL_CONTENTIONS,
                lock.contentions().saturating_sub(contentions),
            );
        }
        SetLastError(saved);
    }
    Some((lock, token))
}
#[inline(never)]
fn leave(lock: &crate::local_lock::SharedLock, token: u64) {
    // SAFETY: LastError belongs to this thread, including the intercepted call's result.
    let error = unsafe { GetLastError() };
    if lock.release(token).is_err() {
        DISABLED.store(true, Ordering::Release);
    }
    unsafe {
        SetLastError(error);
    }
}

impl Runtime {
    pub fn inherit(&mut self) {
        // SAFETY: Querying this process's standard handles does not mutate console attachment.
        unsafe {
            for (index, kind) in [
                windows_sys::Win32::System::Console::STD_OUTPUT_HANDLE,
                windows_sys::Win32::System::Console::STD_ERROR_HANDLE,
            ]
            .into_iter()
            .enumerate()
            {
                let mode = self
                    .configuration
                    .inherited_modes
                    .get(index)
                    .copied()
                    .unwrap_or(0);
                if mode & 1 == 0 {
                    continue;
                }
                let value = windows_sys::Win32::System::Console::GetStdHandle(kind);
                let buffer = self
                    .configuration
                    .inherited_buffers
                    .get(index)
                    .copied()
                    .unwrap_or(0);
                let _ =
                    self.modes
                        .register(0, value as u64, v7_hook::state::Target::Output(buffer));
                let _ = self
                    .modes
                    .commit_mode(0, value as u64, if mode & 2 != 0 { 4 } else { 0 });
            }
        }
    }
    pub fn register_buffer(&mut self, handle: HANDLE, identity: u64) {
        self.close(handle);
        let _ = self
            .modes
            .register(0, handle as u64, v7_hook::state::Target::Output(identity));
    }
    pub fn classify(&mut self, handle: HANDLE) -> Option<usize> {
        if let Some(index) = self
            .handles
            .iter()
            .position(|entry| entry.valid && entry.value == handle as usize)
        {
            return Some(index);
        }
        let index = self.handles.iter().position(|entry| !entry.valid)?;
        let known = matches!(
            self.modes.target(0, handle as u64),
            Ok(v7_hook::state::Target::Output(_))
        );
        // SAFETY: Native zero-length WriteConsole validates write access without changing the grid.
        // All probes preserve the caller's error state; they run only on a classification miss.
        let (output, writable, input) = unsafe {
            let error = GetLastError();
            let mut mode = 0;
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
            let console_mode = GetConsoleMode(handle, &raw mut mode) != 0;
            let readable_output =
                console_mode && GetConsoleScreenBufferInfo(handle, &raw mut info) != 0;
            let mut events = 0;
            let input = console_mode
                && !known
                && !readable_output
                && windows_sys::Win32::System::Console::GetNumberOfConsoleInputEvents(
                    handle,
                    &raw mut events,
                ) != 0;
            let mut accepted = 0;
            let empty = 0_u16;
            let writable = (known || readable_output)
                && windows_sys::Win32::System::Console::WriteConsoleW(
                    handle,
                    &raw const empty,
                    0,
                    &raw mut accepted,
                    core::ptr::null(),
                ) != 0;
            SetLastError(error);
            (readable_output || known && writable, writable, input)
        };
        let target = match self.modes.target(0, handle as u64) {
            Ok(target) => target,

            Err(_) => v7_hook::state::Target::Other,
        };
        self.modes.register(0, handle as u64, target).ok()?;
        let identity = match target {
            v7_hook::state::Target::Output(id) => id,
            _ => 0,
        };
        let entry = self.handles.get_mut(index)?;
        *entry = Handle {
            value: handle as usize,
            buffer: identity,
            access: if writable {
                Access::WritableOutput
            } else if output {
                Access::ReadOnlyOutput
            } else if input {
                Access::Input
            } else {
                Access::Other
            },
            vt: false,
            valid: true,
        };
        Some(index)
    }
    pub fn handle(&mut self, handle: HANDLE) -> Option<Handle> {
        let index = self.classify(handle)?;
        self.handles.get(index).copied().map(|mut entry| {
            entry.vt = self
                .endpoint
                .as_ref()
                .and_then(|endpoint| endpoint.output_vt(entry.buffer))
                .unwrap_or_else(|| {
                    self.modes.reported_mode(0, handle as u64, 0).unwrap_or(0) & 4 != 0
                });
            entry
        })
    }
    pub fn requested_vt(&self, entry: Handle) -> bool {
        self.endpoint
            .as_ref()
            .and_then(|endpoint| endpoint.buffer_mode(entry.buffer))
            .unwrap_or_else(|| {
                self.modes
                    .reported_mode(0, entry.value as u64, 0)
                    .unwrap_or(0)
                    & 4
                    != 0
            })
    }
    pub fn invalidate(&mut self, handle: HANDLE) {
        for entry in &mut self.handles {
            if entry.value == handle as usize {
                *entry = EMPTY;
            }
        }
    }
    pub fn close(&mut self, handle: HANDLE) {
        self.invalidate(handle);
        if self.modes.target(0, handle as u64).is_ok() {
            self.modes.invalidate(0, handle as u64);
        }
    }
    pub fn alias(&mut self, original: Handle, destination: HANDLE) {
        self.close(destination);
        if self
            .modes
            .register(
                0,
                destination as u64,
                v7_hook::state::Target::Output(original.buffer),
            )
            .is_ok()
        {
            let _ = self.modes.commit_mode(
                0,
                destination as u64,
                u32::from(self.requested_vt(original)) << 2,
            );
        }
    }
    pub fn invalidate_all(&mut self) {
        self.handles.fill(EMPTY);
        self.modes = v7_hook::state::State::new();
    }

    pub fn mode(&mut self, handle: HANDLE, enabled: bool, no_return: bool) {
        if let Some(entry) = self.handle(handle)
            && let Some(endpoint) = &self.endpoint
        {
            let _ = endpoint.set_output_mode(entry.buffer, enabled, no_return);
        }
        let _ = self
            .modes
            .commit_mode(0, handle as u64, if enabled { 4 } else { 0 });
    }

    pub fn disconnect(&mut self) {
        if let Some(endpoint) = &self.endpoint {
            for entry in &self.handles {
                if entry.valid
                    && entry.output()
                    && let Some(enabled) = endpoint.buffer_mode(entry.buffer)
                {
                    let _ =
                        self.modes
                            .commit_mode(0, entry.value as u64, if enabled { 4 } else { 0 });
                }
            }
        }
        self.endpoint = None;
    }
    pub fn send(&mut self, kind: Kind, buffer: u64, line_feeds: u32) -> bool {
        let notice = Notice {
            kind,
            buffer,
            line_feeds,
            // SAFETY: GetCurrentProcessId has no preconditions.
            process: unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() },
        };
        let result = self
            .endpoint
            .as_mut()
            .is_some_and(|endpoint| endpoint.notify_notice(notice).is_ok());
        if !result {
            self.disconnect();
        }
        result
    }
    pub fn notice(&mut self, kind: Kind, handle: HANDLE, count: u32) {
        let buffer = self
            .handle(handle)
            .map_or(handle as u64, |entry| entry.buffer);
        self.send(kind, buffer, count);
    }
}

/// Diagnostic export used by the S8b-equivalent 10,000-notice measurement loop.
#[unsafe(no_mangle)]
pub extern "system" fn Voyager7BenchNotice() -> i32 {
    access(|runtime| i32::from(runtime.send(Kind::LineFeeds, 0, 0))).unwrap_or(0)
}

/// Snapshot the session's opt-in performance counters for the benchmark supervisor.
/// # Safety
/// `output` must reference at least `count` writable u64 values.
#[cfg(feature = "profiling")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Voyager7ProfileSnapshot(output: *mut u64, count: usize) -> i32 {
    if output.is_null() || count < v7_hook::perf::COUNT {
        return 0;
    }
    access(|runtime| {
        let Some(endpoint) = runtime.endpoint.as_ref() else {
            return 0;
        };
        let values = endpoint.profile_snapshot();
        // SAFETY: The caller provides the stated writable output extent.
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), output, values.len());
        }
        1
    })
    .unwrap_or(0)
}

/// Read process-local injection stages without adding a wire-layout dependency.
/// # Safety
/// `output` must reference at least `count` writable u64 values.
#[cfg(feature = "profiling")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Voyager7InjectionProfile(output: *mut u64, count: usize) -> i32 {
    if output.is_null() || count < v7_hook::perf::INJECTION_STAGES {
        return 0;
    }
    let values = v7_hook::perf::injection_snapshot();
    // SAFETY: The caller supplies the verified writable extent.
    unsafe {
        core::ptr::copy_nonoverlapping(values.as_ptr(), output, values.len());
    }
    1
}
