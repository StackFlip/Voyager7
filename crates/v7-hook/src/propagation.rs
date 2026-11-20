//! Descendant injection preserves caller suspension, errors, environment, and startup parameters.
use core::{
    cell::UnsafeCell,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering},
};
use v7_hook::{initialization::Initialization, injector};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    Security::SECURITY_ATTRIBUTES,
    System::{
        Console::{GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE},
        LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
            GetModuleFileNameW, GetModuleHandleExW,
        },
        Threading::{
            CREATE_SUSPENDED, CreateProcessA, CreateProcessW, PROCESS_INFORMATION, ResumeThread,
            STARTUPINFOA, STARTUPINFOW,
        },
    },
};
struct Path(UnsafeCell<[u16; 32768]>);
// SAFETY: The path is initialized before publishing hooks, then immutable until process exit.
unsafe impl Sync for Path {}
static PATH: Path = Path(UnsafeCell::new([0; 32768]));
static PATH_LENGTH: AtomicU32 = AtomicU32::new(0);
static SKIPPED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static ATTACHED: AtomicU32 = AtomicU32::new(0);

pub fn initialize() -> bool {
    // SAFETY: Pin our own module so patched IATs cannot outlive their code; store an absolute path.
    unsafe {
        let mut module = null_mut();
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            (wide as *const ()).cast(),
            &raw mut module,
        ) == 0
        {
            return false;
        }
        let length = GetModuleFileNameW(module, (*PATH.0.get()).as_mut_ptr(), 32768);
        if length == 0 || length >= 32768 {
            return false;
        }
        PATH_LENGTH.store(length + 1, Ordering::Release);
        true
    }
}
fn configuration(
    outputs: Option<[windows_sys::Win32::Foundation::HANDLE; 2]>,
) -> Option<Initialization> {
    // SAFETY: Hide all observer-probe error state from the caller's native CreateProcess invocation.
    let error = unsafe { GetLastError() };
    let result = crate::runtime::access(|runtime| {
        if runtime.endpoint.is_none() || !runtime.active {
            return None;
        }
        let mut configuration = runtime.configuration;
        configuration.inherited_modes = [0; 2];
        configuration.inherited_buffers = [0; 2];
        // SAFETY: Querying this process's standard handles does not mutate them.
        unsafe {
            for (index, kind) in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
                .into_iter()
                .enumerate()
            {
                let value = outputs
                    .as_ref()
                    .and_then(|values| values.get(index))
                    .copied()
                    .unwrap_or_else(|| GetStdHandle(kind));
                if let Some(handle) = runtime.handle(value)
                    && let (Some(mode), Some(buffer)) = (
                        configuration.inherited_modes.get_mut(index),
                        configuration.inherited_buffers.get_mut(index),
                    )
                {
                    *mode =
                        u32::from(handle.output()) | (u32::from(runtime.requested_vt(handle)) << 1);
                    *buffer = handle.buffer;
                }
            }
        }
        Some(configuration)
    })
    .flatten();
    unsafe {
        SetLastError(error);
    }
    result
}
fn propagated(
    result: i32,
    flags: u32,
    information: *mut PROCESS_INFORMATION,
    configuration: Option<&Initialization>,
) -> i32 {
    if result == 0 || information.is_null() {
        return result;
    }
    // SAFETY: Successful CreateProcess supplied live owned process/thread handles.
    unsafe {
        let error = GetLastError();
        if let Some(configuration) = configuration {
            let started = v7_hook::perf::ticks();
            let length = PATH_LENGTH.load(Ordering::Acquire) as usize;
            let path = core::slice::from_raw_parts((*PATH.0.get()).as_ptr(), length);
            let loaded = if flags & CREATE_SUSPENDED != 0 {
                // A caller-requested suspension must not run its main thread.
                injector::initialize(
                    (*information).hProcess,
                    (*information).dwProcessId,
                    path,
                    "v7-hook.dll",
                    configuration,
                )
            } else {
                injector::apc::initialize(
                    (*information).hProcess,
                    (*information).hThread,
                    (*information).dwProcessId,
                    path,
                    configuration,
                )
            };
            match loaded {
                Ok(injector::Loaded::Acknowledged) => {
                    ATTACHED.fetch_add(1, Ordering::Relaxed);
                }
                Ok(injector::Loaded::Wow64Skipped) => {
                    SKIPPED.fetch_add(1, Ordering::Relaxed);
                }
                _ => {
                    FAILED.fetch_add(1, Ordering::Relaxed);
                }
            }
            if !matches!(loaded, Ok(injector::Loaded::Acknowledged)) {
                restore_native_output(configuration, (*information).dwProcessId);
            }
            #[cfg(feature = "profiling")]
            crate::runtime::access(|runtime| {
                if let Some(endpoint) = &runtime.endpoint {
                    endpoint.profile_add(
                        v7_hook::perf::PROPAGATE_TICKS,
                        v7_hook::perf::ticks().saturating_sub(started),
                    );
                    endpoint.profile_add(v7_hook::perf::PROPAGATIONS, 1);
                }
            });
            #[cfg(not(feature = "profiling"))]
            let _ = started;
        }
        if flags & CREATE_SUSPENDED == 0 {
            ResumeThread((*information).hThread);
        }
        SetLastError(error);
        result
    }
}
/// The child writes native cells the hook never sees: hand its output buffer to
/// native, from an implicit stream or from an application that requested VT.
fn restore_native_output(configuration: &Initialization, child: u32) {
    crate::runtime::access(|runtime| {
        if let Some(endpoint) = runtime.endpoint.as_mut()
            && let Some(buffer) = endpoint.active_buffer()
            && configuration.inherited_buffers.contains(&buffer)
        {
            let _ = endpoint.restore_native_output(buffer, child);
        }
    });
}

fn eligible(flags: u32) -> bool {
    // New/detached consoles belong to a different Surface; debugging must retain its event ordering.
    flags & (0x0000_0003 | 0x0000_0008 | 0x0000_0010 | 0x0004_0000 | 0x0040_0000 | 0x0800_0000) == 0
}
unsafe fn prepare_shell<T: Copy + Into<u16> + TryFrom<u16>>(
    command: *const T,
    output: &mut [T],
) -> bool {
    let integrated = crate::runtime::access(|runtime| {
        runtime
            .endpoint
            .as_ref()
            .is_some_and(v7_hook::transport::Endpoint::integrated)
    })
    .unwrap_or(false);
    if command.is_null() || !integrated {
        return false;
    }
    for count in 0..4096 {
        // SAFETY: The caller supplies the same terminated command required by CreateProcess.
        if unsafe { command.add(count).read() }.into() == 0 {
            // SAFETY: The preceding bounded scan established this readable prefix.
            let source = unsafe { core::slice::from_raw_parts(command, count) };
            return v7_hook::shell::prepare(source, output).is_some();
        }
    }
    false
}
pub unsafe extern "system" fn wide(
    application: *const u16,
    command: *mut u16,
    process_security: *const SECURITY_ATTRIBUTES,
    thread_security: *const SECURITY_ATTRIBUTES,
    inherit: i32,
    flags: u32,
    environment: *const core::ffi::c_void,
    directory: *const u16,
    startup: *const STARTUPINFOW,
    information: *mut PROCESS_INFORMATION,
) -> i32 {
    // SAFETY: Forward all parameters unchanged except our temporary suspension when propagation applies.
    unsafe {
        let configuration = if eligible(flags) {
            let outputs = if !startup.is_null() && (*startup).dwFlags & 0x100 != 0 {
                Some([(*startup).hStdOutput, (*startup).hStdError])
            } else {
                None
            };
            configuration(outputs)
        } else {
            None
        };
        let creation_flags = if configuration.is_some() {
            flags | CREATE_SUSPENDED
        } else {
            flags
        };
        let mut prepared = [0_u16; 4096];
        let command = if configuration.is_some() && prepare_shell(command, &mut prepared) {
            prepared.as_mut_ptr()
        } else {
            command
        };
        let result = CreateProcessW(
            application,
            command,
            process_security,
            thread_security,
            inherit,
            creation_flags,
            environment,
            directory,
            startup,
            information,
        );
        if configuration.is_none() {
            return result;
        }
        propagated(result, flags, information, configuration.as_ref())
    }
}
pub unsafe extern "system" fn narrow(
    application: *const u8,
    command: *mut u8,
    process_security: *const SECURITY_ATTRIBUTES,
    thread_security: *const SECURITY_ATTRIBUTES,
    inherit: i32,
    flags: u32,
    environment: *const core::ffi::c_void,
    directory: *const u8,
    startup: *const STARTUPINFOA,
    information: *mut PROCESS_INFORMATION,
) -> i32 {
    // SAFETY: The A variant retains the caller's encoding and environment semantics.
    unsafe {
        let configuration = if eligible(flags) {
            let outputs = if !startup.is_null() && (*startup).dwFlags & 0x100 != 0 {
                Some([(*startup).hStdOutput, (*startup).hStdError])
            } else {
                None
            };
            configuration(outputs)
        } else {
            None
        };
        let creation_flags = if configuration.is_some() {
            flags | CREATE_SUSPENDED
        } else {
            flags
        };
        let mut prepared = [0_u8; 4096];
        let command = if configuration.is_some() && prepare_shell(command, &mut prepared) {
            prepared.as_mut_ptr()
        } else {
            command
        };
        let result = CreateProcessA(
            application,
            command,
            process_security,
            thread_security,
            inherit,
            creation_flags,
            environment,
            directory,
            startup,
            information,
        );
        if configuration.is_none() {
            return result;
        }
        propagated(result, flags, information, configuration.as_ref())
    }
}
#[unsafe(no_mangle)]
pub extern "system" fn Voyager7PropagationCounts() -> u64 {
    (u64::from(ATTACHED.load(Ordering::Relaxed)) << 40)
        | (u64::from(SKIPPED.load(Ordering::Relaxed)) << 20)
        | u64::from(FAILED.load(Ordering::Relaxed))
}
