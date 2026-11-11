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
    ReadOnlyOutput,
    WritableOutput,
}
impl Handle {
    pub fn output(self) -> bool {
        !matches!(self.access, Access::Other)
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
    pub configuration: Initialization,
    pub handles: [Handle; HANDLES],
    modes: v7_hook::state::State<HANDLES>,
}
struct Shared(UnsafeCell<Option<Runtime>>);
// SAFETY: Access is exclusive under LOCK, including abandonment recovery.
unsafe impl Sync for Shared {}
static SHARED: Shared = Shared(UnsafeCell::new(None));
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
    // SAFETY: Static metadata and the current-process pseudo-handle outlive this process-lifetime lock.
    let lock = crate::local_lock::SharedLock::new(
        core::ptr::addr_of!(METADATA),
        unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() },
        &prefix,
        true,
    )?;
    // SAFETY: Initialization is single-use, before any patched function is published.
    unsafe {
        *SHARED.0.get() = Some(Runtime {
            endpoint: Some(endpoint),
            active: false,
            configuration: *configuration,
            handles: [EMPTY; HANDLES],
            modes: v7_hook::state::State::new(),
        });
        *LOCK.0.get() = Some(lock);
    }
    Ok(())
}
pub fn access<T>(action: impl FnOnce(&mut Runtime) -> T) -> Option<T> {
    if DISABLED.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: LOCK is immutable after initialization and internally synchronizes registration/ownership.
    let lock = unsafe { (&*LOCK.0.get()).as_ref()? };
    // SAFETY: Preserve API error state across our own synchronization operations.
    let saved = unsafe { GetLastError() };
    let Ok(token) = lock.acquire() else {
        unsafe {
            SetLastError(saved);
        }
        return None;
    };
    let recoveries = lock.recoveries();
    if DISABLED.load(Ordering::Acquire) || recoveries != RECOVERED.load(Ordering::Relaxed) {
        // A killed local owner could interrupt any mutation. Do not inspect/drop its possibly
        // interrupted Rust state. Disable this process's observer and let the scraper reconcile.
        RECOVERED.store(recoveries, Ordering::Relaxed);
        DISABLED.store(true, Ordering::Release);
        let _ = lock.release(token);
        unsafe {
            SetLastError(saved);
        }
        return None;
    }
    // SAFETY: The process-local ownership token exclusively protects all references into SHARED.
    unsafe {
        SetLastError(saved);
        let result = (&mut *SHARED.0.get()).as_mut().map(action);
        let error = GetLastError();
        if lock.release(token).is_err() {
            DISABLED.store(true, Ordering::Release);
        }
        SetLastError(error);
        result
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
        let (output, writable) = unsafe {
            let error = GetLastError();
            let mut mode = 0;
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
            let readable_output = GetConsoleMode(handle, &raw mut mode) != 0
                && GetConsoleScreenBufferInfo(handle, &raw mut info) != 0;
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
            (readable_output || known && writable, writable)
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
                .and_then(|endpoint| endpoint.buffer_mode(entry.buffer))
                .unwrap_or_else(|| {
                    self.modes.reported_mode(0, handle as u64, 0).unwrap_or(0) & 4 != 0
                });
            entry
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
            let _ = self
                .modes
                .commit_mode(0, destination as u64, if original.vt { 4 } else { 0 });
        }
    }
    pub fn invalidate_all(&mut self) {
        self.handles.fill(EMPTY);
        self.modes = v7_hook::state::State::new();
    }

    pub fn mode(&mut self, handle: HANDLE, enabled: bool) {
        if let Some(entry) = self.handle(handle)
            && let Some(endpoint) = &self.endpoint
        {
            let _ = endpoint.set_buffer_mode(entry.buffer, enabled);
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
