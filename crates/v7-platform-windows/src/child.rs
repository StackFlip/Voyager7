//! Console programs that CLI actions run and wait for (`+ssh`): found on
//! PATH, started on the caller's console with its standard handles or with
//! pipes, and waited for. The GUI-subsystem executable has no console of its
//! own, so it joins its parent's first; otherwise each child would open a
//! console window of its own.
use alloc::{string::String, vec::Vec};
use core::ptr;
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetFileAttributesW, INVALID_FILE_ATTRIBUTES, OPEN_EXISTING, ReadFile, WriteFile,
    },
    System::{
        Console::{
            GetConsoleWindow, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
            SetConsoleCtrlHandler,
        },
        Pipes::CreatePipe,
        Threading::{
            CREATE_NO_WINDOW, CreateProcessW, GetCurrentProcess, GetExitCodeProcess, INFINITE,
            PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
        },
    },
};

/// The pipe that carries bytes to a child's standard input. The bytes must
/// fit, so writing them never waits for the child to read.
const INPUT_PIPE_BYTES: u32 = 64 * 1024;
/// A captured standard output keeps at most this much; the rest is read and
/// dropped so the child never blocks on a full pipe.
const CAPTURE_BYTES_MAX: usize = 1024 * 1024;
/// Reads before a captured child is abandoned: 4 GiB of output.
const CAPTURE_READS_MAX: usize = 1 << 20;
/// `ERROR_FILE_NOT_FOUND`.
pub const FILE_NOT_FOUND: u32 = 2;

/// A child's standard input.
#[derive(Debug, Clone, Copy)]
pub enum Input<'a> {
    /// This process's standard input (the console).
    Inherit,
    /// The NUL device.
    Null,
    /// These bytes, then end of file.
    Bytes(&'a [u8]),
}

/// A child's standard output or error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Inherit,
    Null,
    /// Returned in [`Finished::stdout`]; standard output only.
    Capture,
}

/// A child that ran to completion.
#[derive(Debug)]
pub struct Finished {
    pub code: u32,
    pub stdout: Vec<u8>,
}

/// Owned handle, closed on drop.
#[derive(Debug)]
struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: This wrapper owns the live handle.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

unsafe extern "system" fn survive(event: u32) -> i32 {
    // Ctrl+C and Ctrl+Break reach the child, which shares the console; this
    // process stays to report the child's status, as voyager7.com does.
    i32::from(event <= 1)
}

/// Join the caller's console, keeping redirected standard handles, and
/// outlive Ctrl+C while children run. Returns whether there is a console.
#[must_use]
pub fn share_console() -> bool {
    // SAFETY: Queries this process's console; the handler has the right ABI
    // and static lifetime. Handlers are not inherited by children.
    unsafe {
        if GetConsoleWindow().is_null() {
            crate::cli::attach_parent();
        }
        SetConsoleCtrlHandler(Some(survive), 1);
        !GetConsoleWindow().is_null()
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn is_file(path: &str) -> bool {
    // SAFETY: The terminated name lives through the call.
    let attributes = unsafe { GetFileAttributesW(wide(path).as_ptr()) };
    attributes != INVALID_FILE_ATTRIBUTES && attributes & FILE_ATTRIBUTE_DIRECTORY == 0
}

/// The program to run for `name`: a path (with `\`, `/` or `:`) as given, or
/// with `.exe` added; otherwise the first `name`, `name.com` or `name.exe` in
/// a PATH folder. The current folder and this program's folder are not
/// searched, unlike `CreateProcessW`'s own lookup.
/// # Errors
/// Returns [`FILE_NOT_FOUND`].
pub fn find(name: &str) -> Result<String, u32> {
    let suffixes = ["", ".com", ".exe"];
    if name.contains(['\\', '/', ':']) {
        return [name.into(), alloc::format!("{name}.exe")]
            .into_iter()
            .find(|path| is_file(path))
            .ok_or(FILE_NOT_FOUND);
    }
    let path = crate::fonts::environment("PATH");
    for folder in path.split(';').map(|f| f.trim().trim_matches('"')) {
        if folder.is_empty() {
            continue;
        }
        let folder = folder.trim_end_matches(['\\', '/']);
        for suffix in suffixes {
            // A bare name without an extension is not a program.
            if suffix.is_empty() && !name.contains('.') {
                continue;
            }
            let candidate = alloc::format!("{folder}\\{name}{suffix}");
            if is_file(&candidate) {
                return Ok(candidate);
            }
        }
    }
    Err(FILE_NOT_FOUND)
}

/// Set an environment variable that children inherit.
/// # Errors
/// Returns the Windows error.
pub fn set_variable(name: &str, value: &str) -> Result<(), u32> {
    // SAFETY: Both strings are terminated and live through the call.
    if unsafe {
        windows_sys::Win32::System::Environment::SetEnvironmentVariableW(
            wide(name).as_ptr(),
            wide(value).as_ptr(),
        )
    } == 0
    {
        // SAFETY: Immediately follows the failed call.
        return Err(unsafe { GetLastError() });
    }
    Ok(())
}

/// An inheritable copy of this process's standard handle, or of NUL.
fn standard(kind: u32, null: bool) -> Result<Owned, u32> {
    // SAFETY: Borrowed standard handles are duplicated, never closed here;
    // NUL is opened with a terminated name and an inheritable descriptor.
    unsafe {
        if null {
            let security = windows_sys::Win32::Security::SECURITY_ATTRIBUTES {
                nLength: u32::try_from(core::mem::size_of::<
                    windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
                >())
                .unwrap_or(0),
                lpSecurityDescriptor: ptr::null_mut(),
                bInheritHandle: 1,
            };
            let handle = CreateFileW(
                windows_sys::core::w!("NUL"),
                0xc000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                &raw const security,
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(GetLastError());
            }
            return Ok(Owned(handle));
        }
        let handle = GetStdHandle(kind);
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Ok(Owned(ptr::null_mut()));
        }
        let mut copy = ptr::null_mut();
        if DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &raw mut copy,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            return Err(GetLastError());
        }
        Ok(Owned(copy))
    }
}

/// `(read, write)`, with only the end named by `inherit_read` inheritable.
fn pipe(inherit_read: bool) -> Result<(Owned, Owned), u32> {
    let (mut read, mut write) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: Both outputs are writable; the default descriptor is private.
    unsafe {
        if CreatePipe(&raw mut read, &raw mut write, ptr::null(), INPUT_PIPE_BYTES) == 0 {
            return Err(GetLastError());
        }
    }
    let (read, write) = (Owned(read), Owned(write));
    let child = if inherit_read { &read } else { &write };
    // SAFETY: The handle is owned and live.
    if unsafe {
        windows_sys::Win32::Foundation::SetHandleInformation(
            child.0,
            windows_sys::Win32::Foundation::HANDLE_FLAG_INHERIT,
            windows_sys::Win32::Foundation::HANDLE_FLAG_INHERIT,
        )
    } == 0
    {
        // SAFETY: Immediately follows the failed call.
        return Err(unsafe { GetLastError() });
    }
    Ok((read, write))
}

/// The child's three handles and the ends this process keeps.
struct Streams {
    child: [Owned; 3],
    input: Option<Owned>,
    capture: Option<Owned>,
}

fn streams(stdin: Input<'_>, stdout: Output, stderr: Output) -> Result<Streams, u32> {
    let (child_in, input) = match stdin {
        Input::Inherit => (standard(STD_INPUT_HANDLE, false)?, None),
        Input::Null => (standard(0, true)?, None),
        Input::Bytes(bytes) => {
            assert!(
                bytes.len() < INPUT_PIPE_BYTES as usize,
                "the input must fit the pipe"
            );
            let (read, write) = pipe(true)?;
            (read, Some(write))
        }
    };
    let (child_out, capture) = match stdout {
        Output::Inherit => (standard(STD_OUTPUT_HANDLE, false)?, None),
        Output::Null => (standard(0, true)?, None),
        Output::Capture => {
            let (read, write) = pipe(false)?;
            (write, Some(read))
        }
    };
    assert!(
        stderr != Output::Capture,
        "only standard output is captured"
    );
    let child_err = standard(STD_ERROR_HANDLE, stderr == Output::Null)?;
    Ok(Streams {
        child: [child_in, child_out, child_err],
        input,
        capture,
    })
}

/// Run `application` with the full `command_line` and wait for it.
/// `console` says whether this process shares a console ([`share_console`]);
/// without one, children get no console window either.
/// # Errors
/// Returns the Windows error that kept it from starting.
pub fn run(
    application: &str,
    command_line: &str,
    console: bool,
    (stdin, stdout, stderr): (Input<'_>, Output, Output),
) -> Result<Finished, u32> {
    let streams = streams(stdin, stdout, stderr)?;
    let mut command = wide(command_line);
    // SAFETY: Zero-initialized C structs; cb is set before use.
    let mut startup: STARTUPINFOW = unsafe { core::mem::zeroed() };
    startup.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).map_err(|_| 87_u32)?;
    startup.dwFlags = STARTF_USESTDHANDLES;
    let [child_in, child_out, child_err] = &streams.child;
    startup.hStdInput = child_in.0;
    startup.hStdOutput = child_out.0;
    startup.hStdError = child_err.0;
    // SAFETY: Output-only struct.
    let mut process: PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    // SAFETY: Names and command line are terminated and live; the command
    // buffer is mutable as CreateProcessW requires; handles are inheritable.
    let created = unsafe {
        CreateProcessW(
            wide(application).as_ptr(),
            command.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            if console { 0 } else { CREATE_NO_WINDOW },
            ptr::null(),
            ptr::null(),
            &raw const startup,
            &raw mut process,
        )
    };
    if created == 0 {
        // SAFETY: Immediately follows the failed call.
        return Err(unsafe { GetLastError() });
    }
    let (process, thread) = (Owned(process.hProcess), Owned(process.hThread));
    drop(thread);
    // The child owns its copies now; the ends kept here must be the only
    // others, so end of file reaches each side.
    let Streams {
        child,
        input,
        capture,
    } = streams;
    drop(child);
    if let (Some(input), Input::Bytes(bytes)) = (input, stdin) {
        write_all(&input, bytes);
    }
    let stdout = capture.map(|read| read_all(&read)).unwrap_or_default();
    let mut code = 0;
    // SAFETY: The process handle is owned and live; code is writable.
    unsafe {
        WaitForSingleObject(process.0, INFINITE);
        if GetExitCodeProcess(process.0, &raw mut code) == 0 {
            return Err(GetLastError());
        }
    }
    Ok(Finished { code, stdout })
}

/// Write everything; a child that exits early just ends the write.
fn write_all(handle: &Owned, bytes: &[u8]) {
    let mut rest = bytes;
    // Each successful write takes at least one byte.
    for _ in 0..bytes.len() {
        if rest.is_empty() {
            return;
        }
        let mut written = 0;
        // SAFETY: The slice is readable; synchronous pipe write.
        if unsafe {
            WriteFile(
                handle.0,
                rest.as_ptr(),
                u32::try_from(rest.len()).unwrap_or(u32::MAX),
                &raw mut written,
                ptr::null_mut(),
            )
        } == 0
            || written == 0
        {
            return;
        }
        rest = rest.get(written as usize..).unwrap_or_default();
    }
}

/// Read to end of file, keeping at most [`CAPTURE_BYTES_MAX`].
fn read_all(handle: &Owned) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    for _ in 0..CAPTURE_READS_MAX {
        let mut read = 0;
        // SAFETY: The buffer is writable for its length; synchronous read.
        if unsafe {
            ReadFile(
                handle.0,
                buffer.as_mut_ptr(),
                4096,
                &raw mut read,
                ptr::null_mut(),
            )
        } == 0
            || read == 0
        {
            return bytes;
        }
        let room = CAPTURE_BYTES_MAX.saturating_sub(bytes.len());
        bytes.extend_from_slice(buffer.get(..(read as usize).min(room)).unwrap_or_default());
    }
    bytes
}

/// Seconds since 1970-01-01 UTC.
#[must_use]
pub fn unix_time() -> i64 {
    // SAFETY: Output-only struct.
    let mut time = unsafe { core::mem::zeroed() };
    // SAFETY: time is writable.
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&raw mut time);
    };
    let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    // FILETIME counts 100 ns from 1601; 11644473600 s separate the epochs.
    i64::try_from(ticks / 10_000_000).unwrap_or(i64::MAX) - 11_644_473_600
}
