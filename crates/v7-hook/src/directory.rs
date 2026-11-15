//! Successful directory changes publish the absolute OS result, never the caller's argument.
use v7_hook::protocol::{Kind, Record};
struct Scratch(core::cell::UnsafeCell<[u16; 32768]>);
// SAFETY: Only publish_current uses this scratch, while holding the process-local runtime ownership lock.
unsafe impl Sync for Scratch {}
static DIRECTORY: Scratch = Scratch(core::cell::UnsafeCell::new([0; 32768]));
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    System::{
        Environment::{GetCurrentDirectoryW, SetCurrentDirectoryA, SetCurrentDirectoryW},
        Threading::GetCurrentProcessId,
    },
};

pub unsafe extern "system" fn wide(path: *const u16) -> i32 {
    // SAFETY: The native API validates the original caller pointer and path.
    change(|| unsafe { SetCurrentDirectoryW(path) })
}
pub unsafe extern "system" fn narrow(path: *const u8) -> i32 {
    // SAFETY: Retain the native A variant's encoding and failure semantics.
    change(|| unsafe { SetCurrentDirectoryA(path) })
}
fn change(mut native: impl FnMut() -> i32) -> i32 {
    let result = crate::runtime::access(|runtime| {
        let result = native();
        // SAFETY: Error state is thread-local. Only successful calls query the OS's absolute directory.
        unsafe {
            let error = GetLastError();
            if result != 0 {
                publish_current(runtime, false);
            }
            SetLastError(error);
        }
        result
    });
    result.unwrap_or_else(native)
}
pub(super) fn publish_reader(runtime: &mut crate::runtime::Runtime) {
    // SAFETY: This process remains live for the entire reader call.
    let process = unsafe { GetCurrentProcessId() };
    let changed = runtime
        .endpoint
        .as_ref()
        .is_some_and(|e| e.claim_reader(process));
    if changed || !runtime.reader_claimed {
        runtime.reader_claimed = true;
        if runtime.shell.is_none() {
            runtime.shell = Some(shell_image());
        }
        publish_current(runtime, true);
    }
}
/// Whether this process's own image is an interactive shell.
fn shell_image() -> bool {
    let mut path = [0_u16; 520];
    // SAFETY: Writable buffer of the stated length; a null module names this process's image.
    let count = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            core::ptr::null_mut(),
            path.as_mut_ptr(),
            520,
        )
    };
    // A truncated path still ends in the image's name only if it fitted.
    count > 0
        && count < 520
        && path
            .get(..count as usize)
            .is_some_and(v7_hook::shell::interactive_image)
}
fn publish_current(runtime: &mut crate::runtime::Runtime, foreground: bool) {
    // SAFETY: The caller holds the runtime lock; no other directory publication can borrow this scratch.
    let directory = unsafe { &mut *DIRECTORY.0.get() };
    // SAFETY: The buffer has the full documented Windows path capacity.
    let count = unsafe { GetCurrentDirectoryW(32768, directory.as_mut_ptr()) };
    if count > 0
        && count < 32768
        && let Some(path) = directory.get(..count as usize)
        && let Some(endpoint) = runtime.endpoint.as_mut()
    {
        let claim = if !foreground {
            0
        } else if runtime.shell == Some(true) {
            12
        } else {
            4
        };
        let sent = endpoint.serialize_call(|endpoint| send_directory(endpoint, path, claim));
        if sent.is_err() {
            runtime.disconnect();
        }
    }
}
fn send_directory(
    endpoint: &mut v7_hook::transport::Endpoint,
    path: &[u16],
    claim: u32,
) -> Result<(), v7_hook::transport::Error> {
    let mut consumed = 0;
    // The fixed Windows path cap bounds publication to at most seventeen records.
    for _ in 0..17 {
        let Some(source) = path.get(consumed..) else {
            return Err(v7_hook::transport::Error::InvalidName);
        };
        if source.is_empty() {
            return Ok(());
        }
        let mut record = Record::empty(Kind::CurrentDirectory);
        let units = v7_hook::text::utf16_le_chunk(source, &mut record.data);
        if units == 0 {
            return Err(v7_hook::transport::Error::InvalidName);
        }
        record.length = u32::try_from(units * 2).unwrap_or(0);
        record.boundaries = u32::from(consumed == 0)
            | if consumed + units == path.len() { 2 } else { 0 }
            | if consumed == 0 { claim } else { 0 };
        // SAFETY: GetCurrentProcessId has no preconditions.
        record.process = unsafe { GetCurrentProcessId() };
        endpoint.send(record)?;
        consumed += units;
    }
    if consumed == path.len() {
        Ok(())
    } else {
        Err(v7_hook::transport::Error::InvalidName)
    }
}
