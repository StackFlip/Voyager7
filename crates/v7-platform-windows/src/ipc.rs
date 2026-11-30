//! Local message-mode IPC, restricted to this interactive logon SID.
//! All server operations use `PIPE_NOWAIT`; a bounded poll never waits for a client.
use alloc::{format, string::String, vec, vec::Vec};
use core::{fmt::Write, ptr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree},
    Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    },
    Security::{GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_GROUPS, TOKEN_QUERY, TokenGroups},
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile,
        WriteFile,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_NOWAIT,
            PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, WaitNamedPipeW,
        },
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};
const LIMIT: usize = 16384;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn logon_sid() -> Result<String, u32> {
    // SAFETY: Pseudo handle remains valid throughout the query.
    token_logon(unsafe { GetCurrentProcess() })
}
fn token_logon(process: HANDLE) -> Result<String, u32> {
    // SAFETY: Token buffers are aligned, sized by the API, and handles are released.
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &raw mut token) == 0 {
            return Err(GetLastError());
        }
        let mut length = 0;
        GetTokenInformation(token, TokenGroups, ptr::null_mut(), 0, &raw mut length);
        let mut buffer = vec![0usize; (length as usize).div_ceil(core::mem::size_of::<usize>())];
        let ok = GetTokenInformation(
            token,
            TokenGroups,
            buffer.as_mut_ptr().cast(),
            length,
            &raw mut length,
        );
        CloseHandle(token);
        if ok == 0 {
            return Err(GetLastError());
        }
        let groups = &*buffer.as_ptr().cast::<TOKEN_GROUPS>();
        for group in core::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize)
        {
            if group.Attributes & 0xc000_0000 != 0xc000_0000 {
                continue;
            }
            let mut text = ptr::null_mut();
            if ConvertSidToStringSidW(group.Sid, &raw mut text) == 0 {
                return Err(GetLastError());
            }
            let mut n = 0;
            while *text.add(n) != 0 {
                n += 1;
            }
            let sid = String::from_utf16_lossy(core::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
            return Ok(sid);
        }
    }
    Err(5)
}
fn endpoint(class: &str) -> Result<(String, String), u32> {
    if class.len() > 96 || class.contains('\0') {
        return Err(87);
    }
    let sid = logon_sid()?;
    let mut name = format!(r"\\.\pipe\Voyager7-v1-{sid}-");
    for byte in class.bytes() {
        let _ = write!(name, "{byte:02x}");
    }
    // Elevated and normal instances never join each other: a "Run as
    // administrator" launch must not open its window in a normal process (or
    // the reverse), whose shield would then be wrong. Both token halves share
    // the logon SID, so the endpoint names the elevation (docs/w68).
    if crate::elevation::shield() {
        name.push_str("-admin");
    }
    Ok((name, sid))
}
#[derive(Debug)]
pub struct Server {
    pipe: HANDLE,
    timer: usize,
    connected: bool,
    deadline: u64,
    replied: bool,
}
impl Server {
    /// # Errors
    /// Fails closed if the logon ACL or unique endpoint cannot be created.
    pub fn open(class: &str) -> Result<Self, u32> {
        let (name, sid) = endpoint(class)?;
        let name = wide(&name);
        let acl = wide(&format!("D:P(A;;RC;;;OW)(A;;GA;;;{sid})"));
        // SAFETY: The explicit protected DACL lives through pipe creation; no handle inheritance.
        unsafe {
            let mut descriptor = ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                acl.as_ptr(),
                1,
                &raw mut descriptor,
                ptr::null_mut(),
            ) == 0
            {
                return Err(GetLastError());
            }
            let security = SECURITY_ATTRIBUTES {
                nLength: u32::try_from(core::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let pipe = CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_MESSAGE
                    | PIPE_READMODE_MESSAGE
                    | PIPE_NOWAIT
                    | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64,
                16384,
                0,
                &raw const security,
            );
            let error = GetLastError();
            LocalFree(descriptor);
            if pipe == INVALID_HANDLE_VALUE {
                return Err(error);
            }
            let timer = SetTimer(ptr::null_mut(), 0, 50, None);
            if timer == 0 {
                CloseHandle(pipe);
                return Err(GetLastError());
            }
            Ok(Self {
                pipe,
                timer,
                connected: false,
                deadline: 0,
                replied: false,
            })
        }
    }
    /// Read at most one bounded request. Incomplete/oversized clients are disconnected.
    pub fn poll(&mut self, validate: impl FnOnce(&[String]) -> bool) -> Option<Vec<String>> {
        // SAFETY: PIPE_NOWAIT makes connect/read/write nonblocking, including hostile clients.
        unsafe {
            if !self.connected {
                if ConnectNamedPipe(self.pipe, ptr::null_mut()) == 0 && GetLastError() != 535 {
                    return None;
                }
                self.connected = true;
                self.deadline = windows_sys::Win32::System::SystemInformation::GetTickCount64()
                    .saturating_add(2000);
            }
            if self.replied {
                let mut available = 0;
                let alive = windows_sys::Win32::System::Pipes::PeekNamedPipe(
                    self.pipe,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &raw mut available,
                    ptr::null_mut(),
                ) != 0;
                if alive
                    && windows_sys::Win32::System::SystemInformation::GetTickCount64()
                        < self.deadline
                {
                    return None;
                }
                DisconnectNamedPipe(self.pipe);
                self.connected = false;
                self.replied = false;
                return None;
            }
            let mut bytes = [0u8; LIMIT];
            let mut count = 0;
            let ok = ReadFile(
                self.pipe,
                bytes.as_mut_ptr(),
                16384,
                &raw mut count,
                ptr::null_mut(),
            );
            if ok == 0
                && GetLastError() == 232
                && windows_sys::Win32::System::SystemInformation::GetTickCount64() < self.deadline
            {
                return None;
            }
            let request = (ok != 0)
                .then(|| v7_core::ipc::decode(bytes.get(..count as usize).unwrap_or_default()))
                .flatten();
            let request = request.filter(|args| validate(args));
            let mut written = 0;
            let status = u8::from(request.is_some());
            WriteFile(
                self.pipe,
                &raw const status,
                1,
                &raw mut written,
                ptr::null_mut(),
            );
            self.replied = true;
            self.deadline = windows_sys::Win32::System::SystemInformation::GetTickCount64()
                .saturating_add(2000);
            request
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        // SAFETY: Both resources belong to this coordinator and have no pending operations.
        unsafe {
            KillTimer(ptr::null_mut(), self.timer);
            CloseHandle(self.pipe);
        }
    }
}
/// Send from the CLI. No server means the caller may start the application.
/// # Errors
/// Returns pipe access, timeout, size or protocol failures.
pub fn send(class: &str, args: &[String]) -> Result<bool, u32> {
    exchange(class, false, &mut |_| Ok(args.to_vec()), &mut |_| {})
}
/// `send`, letting the running instance take the foreground from this
/// process (`AllowSetForegroundWindow`), as showing the quick terminal must.
/// # Errors
/// Returns pipe access, timeout, size or protocol failures.
pub fn send_activating(class: &str, args: &[String]) -> Result<bool, u32> {
    exchange(class, true, &mut |_| Ok(args.to_vec()), &mut |_| {})
}
/// Send `args` plus a received console whose handles are duplicated into the
/// running instance (`--v7-handoff=`, ADR 0014). This process keeps its own
/// copies; on any failure the copies made in the other process are closed.
/// # Errors
/// Returns pipe access, handle duplication, timeout or protocol failures.
pub fn send_handoff(
    class: &str,
    args: &[String],
    handoff: &v7_core::default_terminal::Handoff,
) -> Result<bool, u32> {
    use windows_sys::Win32::Foundation::{
        DUPLICATE_CLOSE_SOURCE, DUPLICATE_SAME_ACCESS, DuplicateHandle,
    };
    let local = [
        handoff.input,
        handoff.output,
        handoff.signal,
        handoff.reference,
        handoff.server,
        handoff.client,
    ];
    let mut remote = [0_u64; 6];
    let close_remote = |process: HANDLE, remote: &[u64; 6]| {
        for &handle in remote.iter().filter(|&&h| h != 0) {
            // SAFETY: Closes only the copies this call made in `process`.
            unsafe {
                DuplicateHandle(
                    process,
                    handle as HANDLE,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                    0,
                    DUPLICATE_CLOSE_SOURCE,
                );
            }
        }
    };
    let made = core::cell::Cell::new([0_u64; 6]);
    exchange(
        class,
        false,
        &mut |process| {
            for (slot, &handle) in remote.iter_mut().zip(&local) {
                let mut copy = ptr::null_mut();
                // SAFETY: Our handle is live; the copy belongs to `process`.
                let ok = unsafe {
                    DuplicateHandle(
                        GetCurrentProcess(),
                        handle as HANDLE,
                        process,
                        &raw mut copy,
                        0,
                        0,
                        DUPLICATE_SAME_ACCESS,
                    )
                } != 0;
                if !ok {
                    close_remote(process, &remote);
                    // SAFETY: Reads the failed call's error.
                    return Err(unsafe { GetLastError() });
                }
                *slot = copy as u64;
            }
            made.set(remote);
            let [input, output, signal, reference, server, client] = remote;
            let mut request = args.to_vec();
            request.push(
                v7_core::default_terminal::Handoff {
                    input,
                    output,
                    signal,
                    reference,
                    server,
                    client,
                }
                .argument(),
            );
            Ok(request)
        },
        &mut |process| close_remote(process, &made.get()),
    )
}
/// Connect, authenticate the server, build the request (given the server
/// process opened for handle duplication) and wait for its acknowledgement.
/// `undo` runs when a built request is not acknowledged.
#[allow(clippy::too_many_lines)] // CLI connection authentication and bounded request/ack exchange.
fn exchange(
    class: &str,
    activate: bool,
    build: &mut dyn FnMut(HANDLE) -> Result<Vec<String>, u32>,
    undo: &mut dyn FnMut(HANDLE),
) -> Result<bool, u32> {
    let (name, _) = endpoint(class)?;
    let name = wide(&name);
    // SAFETY: CLI-only synchronous client, bounded request and wait. Server uses a logon-only ACL.
    unsafe {
        if WaitNamedPipeW(name.as_ptr(), 2000) == 0 {
            let error = GetLastError();
            return if error == 2 { Ok(false) } else { Err(error) };
        }
        let pipe = CreateFileW(
            name.as_ptr(),
            0xc000_0000,
            0,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if pipe == INVALID_HANDLE_VALUE {
            return Err(GetLastError());
        }
        let mut pid = 0;
        if windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId(pipe, &raw mut pid) == 0 {
            CloseHandle(pipe);
            return Err(5);
        }
        // PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_DUP_HANDLE.
        let process = windows_sys::Win32::System::Threading::OpenProcess(0x1040, 0, pid);
        let server_sid = token_logon(process);
        if server_sid != logon_sid() {
            CloseHandle(process);
            CloseHandle(pipe);
            return Err(5);
        }
        if activate {
            windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid);
        }
        let args = match build(process) {
            Ok(args) => args,
            Err(error) => {
                CloseHandle(process);
                CloseHandle(pipe);
                return Err(error);
            }
        };
        let mut bytes = Vec::from(b"V7IPC1\0".as_slice());
        for arg in &args {
            bytes.extend_from_slice(arg.as_bytes());
            bytes.push(0);
        }
        if bytes.len() > LIMIT || args.len() > 64 || args.iter().any(|a| a.contains('\0')) {
            undo(process);
            CloseHandle(process);
            CloseHandle(pipe);
            return Err(87);
        }
        let mut count = 0;
        let ok = WriteFile(
            pipe,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).unwrap_or(0),
            &raw mut count,
            ptr::null_mut(),
        );
        if ok == 0 || count as usize != bytes.len() {
            undo(process);
            CloseHandle(process);
            CloseHandle(pipe);
            return Err(5);
        }
        let mut available = 0;
        for _ in 0..200 {
            if windows_sys::Win32::System::Pipes::PeekNamedPipe(
                pipe,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                &raw mut available,
                ptr::null_mut(),
            ) == 0
            {
                break;
            }
            if available > 0 {
                break;
            }
            windows_sys::Win32::System::Threading::Sleep(10);
        }
        let mut status = 0u8;
        let ok = available > 0
            && ReadFile(pipe, &raw mut status, 1, &raw mut count, ptr::null_mut()) != 0
            && status == 1;
        CloseHandle(pipe);
        if !ok {
            undo(process);
            CloseHandle(process);
            return Err(13);
        }
        CloseHandle(process);
    }
    Ok(true)
}

/// Resolve a CLI path against the invoking process directory.
/// # Errors
/// Returns invalid or oversized path errors.
pub fn absolute_directory(path: &str) -> Result<String, u32> {
    let path = if path == "home" {
        crate::fonts::environment("USERPROFILE")
    } else {
        path.into()
    };
    let path = wide(if path == "inherit" { "." } else { &path });
    let mut buffer = vec![0u16; 32768];
    // SAFETY: Bounded output buffer and terminated input path.
    let n = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetFullPathNameW(
            path.as_ptr(),
            32768,
            buffer.as_mut_ptr(),
            ptr::null_mut(),
        )
    } as usize;
    if n == 0 || n >= buffer.len() {
        return Err(87);
    }
    let result = String::from_utf16_lossy(buffer.get(..n).ok_or(87u32)?);
    // SAFETY: Query only, path is terminated.
    let attrs = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(wide(&result).as_ptr())
    };
    if attrs == u32::MAX || attrs & 16 == 0 {
        return Err(3);
    }
    Ok(result)
}
/// Run a synchronous process creation transaction with a temporary directory.
/// # Errors
/// Returns directory query/change errors before `create` runs. Restores the
/// process directory; a failed restore is traced, and `create`'s result kept.
pub fn in_directory<T>(directory: Option<&str>, create: impl FnOnce() -> T) -> Result<T, u32> {
    use windows_sys::Win32::System::Environment::{GetCurrentDirectoryW, SetCurrentDirectoryW};
    let Some(directory) = directory else {
        return Ok(create());
    };
    let mut original = vec![0u16; 32768];
    // SAFETY: Only UI-thread process creation calls change cwd, and it is restored before dispatch resumes.
    unsafe {
        let n = GetCurrentDirectoryW(32768, original.as_mut_ptr());
        if n == 0 || n >= 32768 || SetCurrentDirectoryW(wide(directory).as_ptr()) == 0 {
            return Err(GetLastError());
        }
        let result = create();
        // The program has started: keep it, as dropping it would end it.
        if SetCurrentDirectoryW(original.as_ptr()) == 0 {
            crate::trace(format_args!(
                "the working directory could not be restored ({})",
                GetLastError()
            ));
        }
        Ok(result)
    }
}

/// # Errors
/// Returns module path query failures.
pub fn executable_path() -> Result<String, u32> {
    let mut buffer = vec![0u16; 32768];
    // SAFETY: Writable module-path buffer.
    let n = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            ptr::null_mut(),
            buffer.as_mut_ptr(),
            32768,
        )
    } as usize;
    if n == 0 || n >= buffer.len() {
        return Err(87);
    }
    Ok(String::from_utf16_lossy(buffer.get(..n).ok_or(87u32)?))
}

/// Temporarily override cmd's `PROMPT` for a spawn on the UI thread.
/// # Errors
/// Returns Windows environment update errors.
pub fn with_prompt<T>(prompt: Option<&str>, create: impl FnOnce() -> T) -> Result<T, u32> {
    with_variable("PROMPT", prompt, create)
}
/// Temporarily set one spawn environment variable on the UI thread; the old
/// value (or its absence) is restored afterwards.
/// # Errors
/// Returns a Windows error when the variable cannot be set, before `create`
/// runs. A failed restore is traced, and `create`'s result kept.
pub fn with_variable<T>(
    name: &str,
    value: Option<&str>,
    create: impl FnOnce() -> T,
) -> Result<T, u32> {
    use windows_sys::Win32::System::Environment::{
        GetEnvironmentVariableW, SetEnvironmentVariableW,
    };
    let Some(prompt) = value else {
        return Ok(create());
    };
    let key = wide(name);
    // SAFETY: Only synchronous UI-thread spawn transactions use this override.
    unsafe {
        let count = GetEnvironmentVariableW(key.as_ptr(), ptr::null_mut(), 0);
        let mut old = vec![0u16; count as usize];
        if count > 0 {
            GetEnvironmentVariableW(key.as_ptr(), old.as_mut_ptr(), count);
        }
        if SetEnvironmentVariableW(key.as_ptr(), wide(prompt).as_ptr()) == 0 {
            return Err(GetLastError());
        }
        let result = create();
        // The program has started: keep it, as dropping it would end it.
        if SetEnvironmentVariableW(
            key.as_ptr(),
            if old.is_empty() {
                ptr::null()
            } else {
                old.as_ptr()
            },
        ) == 0
        {
            crate::trace(format_args!(
                "{name} could not be restored ({})",
                GetLastError()
            ));
        }
        Ok(result)
    }
}
