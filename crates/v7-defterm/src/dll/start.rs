//! The `CreateProcessW`/`CreateProcessA` replacements and the hand-over to
//! the agent (ADR 0015, "Decision, per call" and "Hand-over").
use crate::patch::{self, CREATE_PROCESS_A, CREATE_PROCESS_W, Inside};
use core::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use v7_defterm::{Call, flags};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE},
        Globalization::{CP_ACP, MultiByteToWideChar},
        Security::SECURITY_ATTRIBUTES,
        Storage::FileSystem::{
            CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            ReadFile,
        },
        System::{
            Console::GetConsoleWindow,
            Diagnostics::Debug::ReadProcessMemory,
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Memory::{GetProcessHeap, HeapAlloc, HeapFree},
            Threading::{
                PROCESS_INFORMATION, PROCESS_NAME_WIN32, QueryFullProcessImageNameW, ResumeThread,
                STARTUPINFOA, STARTUPINFOEXW, STARTUPINFOW, TerminateProcess,
            },
        },
    },
    core::{BOOL, PCSTR, PCWSTR, PSTR, PWSTR, w},
};

type CreateW = unsafe extern "system" fn(
    PCWSTR,
    PWSTR,
    *const SECURITY_ATTRIBUTES,
    *const SECURITY_ATTRIBUTES,
    BOOL,
    u32,
    *const c_void,
    PCWSTR,
    *const STARTUPINFOW,
    *mut PROCESS_INFORMATION,
) -> BOOL;
type CreateA = unsafe extern "system" fn(
    PCSTR,
    PSTR,
    *const SECURITY_ATTRIBUTES,
    *const SECURITY_ATTRIBUTES,
    BOOL,
    u32,
    *const c_void,
    PCSTR,
    *const STARTUPINFOA,
    *mut PROCESS_INFORMATION,
) -> BOOL;

/// Test builds (`trace` feature): note a decision step in the file the
/// host's `V7_DEFTERM_TRACE` names.
#[cfg(feature = "trace")]
pub fn trace(step: &[u8], value: u32) {
    use windows_sys::Win32::{
        Storage::FileSystem::{FILE_APPEND_DATA, OPEN_ALWAYS, WriteFile},
        System::Environment::GetEnvironmentVariableW,
    };
    let mut path = [0_u16; 260];
    // SAFETY: Bounded output; terminated name.
    let n = unsafe { GetEnvironmentVariableW(w!("V7_DEFTERM_TRACE"), path.as_mut_ptr(), 259) };
    if n == 0 || n >= 259 {
        return;
    }
    let mut line = [0_u8; 96];
    let mut at = 0;
    let digits = (0..8).rev().map(|shift| {
        b"0123456789abcdef"
            .get(((value >> (shift * 4)) & 15) as usize)
            .copied()
            .unwrap_or(b'?')
    });
    for b in step
        .iter()
        .copied()
        .take(80)
        .chain(digits)
        .chain([b'\r', b'\n'])
    {
        if let Some(slot) = line.get_mut(at) {
            *slot = b;
            at += 1;
        }
    }
    // SAFETY: Terminated path; local buffer; handle closed here.
    unsafe {
        let file = CreateFileW(
            path.as_ptr(),
            FILE_APPEND_DATA,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_ALWAYS,
            0,
            null_mut(),
        );
        if file != INVALID_HANDLE_VALUE {
            let mut written = 0;
            WriteFile(
                file,
                line.as_ptr(),
                u32::try_from(at).unwrap_or(0),
                &raw mut written,
                null_mut(),
            );
            CloseHandle(file);
        }
    }
}
#[cfg(not(feature = "trace"))]
#[inline(always)]
pub fn trace(_: &[u8], _: u32) {}

/// The caller's arguments the agent is started with.
struct Start {
    attributes: (*const SECURITY_ATTRIBUTES, *const SECURITY_ATTRIBUTES),
    inherit: BOOL,
    flags: u32,
    environment: *const c_void,
    directory: PCWSTR,
    desktop: PWSTR,
    /// The caller's `STARTUPINFOEX.lpAttributeList` (with
    /// `EXTENDED_STARTUPINFO_PRESENT`), passed on to the agent unchanged.
    attribute_list: *mut c_void,
}

/// The attribute list of a `STARTUPINFOEXW`/`STARTUPINFOEXA` (same layout
/// after the `STARTUPINFO` part) when the flags say there is one.
/// # Safety
/// With `EXTENDED_STARTUPINFO_PRESENT`, `startup` points to a `STARTUPINFOEX`.
unsafe fn attribute_list(flags: u32, startup: *const c_void) -> *mut c_void {
    if flags & flags::EXTENDED_STARTUPINFO_PRESENT == 0 {
        return null_mut();
    }
    // SAFETY: Caller contract.
    let list = unsafe { (*startup.cast::<STARTUPINFOEXW>()).lpAttributeList };
    trace_attributes(list);
    list
}

/// Test builds: the attribute ids in a list (undocumented layout, traced only).
#[cfg(feature = "trace")]
fn trace_attributes(list: *mut c_void) {
    if list.is_null() {
        return;
    }
    // SAFETY: Test builds only; reads the caller's live attribute list.
    unsafe {
        let words = list.cast::<u32>();
        trace(b"attributes present ", *words);
        trace(b"attributes count ", *words.add(2));
        let entries = list.cast::<u8>().add(24).cast::<usize>();
        for i in 0..(*words.add(2)).min(4) as usize {
            trace(b"attribute ", *entries.add(i * 3) as u32);
        }
    }
}
#[cfg(not(feature = "trace"))]
fn trace_attributes(_: *mut c_void) {}

fn caller_console() -> bool {
    // SAFETY: Queries this process's console; no arguments.
    !unsafe { GetConsoleWindow() }.is_null()
}

#[allow(clippy::too_many_arguments)] // CreateProcessW's own signature.
pub unsafe extern "system" fn create_process_w(
    application: PCWSTR,
    command: PWSTR,
    process_attributes: *const SECURITY_ATTRIBUTES,
    thread_attributes: *const SECURITY_ATTRIBUTES,
    inherit: BOOL,
    flags: u32,
    environment: *const c_void,
    directory: PCWSTR,
    startup: *const STARTUPINFOW,
    information: *mut PROCESS_INFORMATION,
) -> BOOL {
    let _inside = Inside::enter();
    // SAFETY: The exact signature of the resolved original.
    let original = unsafe { patch::function::<CreateW>(CREATE_PROCESS_W) };
    // SAFETY: Read only when the caller passed one, as CreateProcessW requires.
    let call = (!startup.is_null()).then(|| unsafe {
        Call {
            flags,
            startup: (*startup).dwFlags,
            show: (*startup).wShowWindow,
            caller_console: caller_console(),
        }
    });
    let take = patch::on() && !information.is_null() && call.is_some_and(v7_defterm::candidate);
    trace(b"W flags ", flags);
    trace(b"W take ", u32::from(take));
    // SAFETY: The caller's own arguments, forwarded (with CREATE_SUSPENDED
    // added only when the start may be taken over).
    let created = unsafe {
        original(
            application,
            command,
            process_attributes,
            thread_attributes,
            inherit,
            if take {
                flags | flags::CREATE_SUSPENDED
            } else {
                flags
            },
            environment,
            directory,
            startup,
            information,
        )
    };
    if take && created != 0 {
        // SAFETY: A process just created suspended for this caller.
        unsafe {
            hand_over(
                &mut *information,
                &Start {
                    attributes: (process_attributes, thread_attributes),
                    inherit,
                    flags,
                    environment,
                    directory,
                    desktop: (*startup).lpDesktop,
                    attribute_list: attribute_list(flags, startup.cast()),
                },
            );
        }
    }
    created
}

#[allow(clippy::too_many_arguments)] // CreateProcessA's own signature.
pub unsafe extern "system" fn create_process_a(
    application: PCSTR,
    command: PSTR,
    process_attributes: *const SECURITY_ATTRIBUTES,
    thread_attributes: *const SECURITY_ATTRIBUTES,
    inherit: BOOL,
    flags: u32,
    environment: *const c_void,
    directory: PCSTR,
    startup: *const STARTUPINFOA,
    information: *mut PROCESS_INFORMATION,
) -> BOOL {
    let _inside = Inside::enter();
    // SAFETY: The exact signature of the resolved original.
    let original = unsafe { patch::function::<CreateA>(CREATE_PROCESS_A) };
    let mut wide_directory = [0_u16; 520];
    let mut wide_desktop = [0_u16; 260];
    // SAFETY: Read only when the caller passed one; strings are NUL-terminated
    // ANSI by CreateProcessA's contract.
    let call = (!startup.is_null()).then(|| unsafe {
        Call {
            flags,
            startup: (*startup).dwFlags,
            show: (*startup).wShowWindow,
            caller_console: caller_console(),
        }
    });
    let take = patch::on()
        && !information.is_null()
        && call.is_some_and(v7_defterm::candidate)
        // SAFETY: As above.
        && unsafe { ansi(directory, &mut wide_directory) }
        && unsafe { ansi((*startup).lpDesktop, &mut wide_desktop) };
    // SAFETY: The caller's own arguments, forwarded.
    let created = unsafe {
        original(
            application,
            command,
            process_attributes,
            thread_attributes,
            inherit,
            if take {
                flags | flags::CREATE_SUSPENDED
            } else {
                flags
            },
            environment,
            directory,
            startup,
            information,
        )
    };
    if take && created != 0 {
        let pointer = |text: &mut [u16], given: bool| {
            if given { text.as_mut_ptr() } else { null_mut() }
        };
        // SAFETY: A process just created suspended for this caller; the
        // converted strings live until the hand-over returns.
        unsafe {
            hand_over(
                &mut *information,
                &Start {
                    attributes: (process_attributes, thread_attributes),
                    inherit,
                    // An ANSI environment block stays ANSI: CreateProcessW
                    // takes either, told by CREATE_UNICODE_ENVIRONMENT.
                    flags,
                    environment,
                    directory: pointer(&mut wide_directory, !directory.is_null()),
                    desktop: pointer(&mut wide_desktop, !(*startup).lpDesktop.is_null()),
                    attribute_list: attribute_list(flags, startup.cast()),
                },
            );
        }
    }
    created
}

/// Convert an optional ANSI string; `false` when it does not fit.
unsafe fn ansi(text: PCSTR, output: &mut [u16]) -> bool {
    if text.is_null() {
        return true;
    }
    // SAFETY: NUL-terminated input (-1 length) into a bounded output.
    let count = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            text,
            -1,
            output.as_mut_ptr(),
            i32::try_from(output.len()).unwrap_or(0),
        )
    };
    count > 0
}

/// One `HeapAlloc` of UTF-16 units, freed on drop.
struct Units {
    pointer: *mut u16,
    length: usize,
}
impl Units {
    fn new(length: usize) -> Option<Self> {
        // SAFETY: The process heap; the size is a small constant multiple.
        let pointer = unsafe { HeapAlloc(GetProcessHeap(), 0, length * 2) }.cast::<u16>();
        (!pointer.is_null()).then_some(Self { pointer, length })
    }
    fn slice(&mut self) -> &mut [u16] {
        // SAFETY: An allocation of `length` units owned by this value; units
        // are written before they are read (callers fill them first).
        unsafe { core::slice::from_raw_parts_mut(self.pointer, self.length) }
    }
}
impl Drop for Units {
    fn drop(&mut self) {
        // SAFETY: Allocated by `new` from the same heap.
        unsafe { HeapFree(GetProcessHeap(), 0, self.pointer.cast()) };
    }
}

const COMMAND: usize = 32_768;
const IMAGE: usize = 1024;
const LINE: usize = COMMAND + IMAGE + 4096;

/// Start the agent in place of the suspended program, or resume the program
/// when it stays where it is. `information` becomes the agent's on success.
unsafe fn hand_over(information: &mut PROCESS_INFORMATION, start: &Start) {
    // SAFETY: Handles from the caller's successful CreateProcess.
    let started = unsafe { agent(information, start) };
    let program = *information;
    match started {
        Some(agent) => {
            // The program never ran: it was created suspended and is ended
            // before its first instruction.
            // SAFETY: Our handles to it; the caller gets the agent's instead.
            unsafe {
                TerminateProcess(program.hProcess, 1223);
                CloseHandle(program.hThread);
                CloseHandle(program.hProcess);
            }
            *information = agent;
        }
        None if start.flags & flags::CREATE_SUSPENDED == 0 => {
            // SAFETY: Suspended by us only; the caller expects it running.
            unsafe { ResumeThread(program.hThread) };
        }
        // The caller resumes it, as it asked.
        None => {}
    }
}

unsafe fn agent(program: &PROCESS_INFORMATION, start: &Start) -> Option<PROCESS_INFORMATION> {
    let config = patch::config();
    let mut buffer = Units::new(COMMAND + IMAGE + LINE)?;
    let (command, rest) = buffer.slice().split_at_mut(COMMAND);
    let (image, line) = rest.split_at_mut(IMAGE);
    let image = image_path(program.hProcess, image)?;
    trace(b"image ", u32::try_from(image.len()).unwrap_or(0));
    // SAFETY: A live process handle with full access.
    let command = unsafe { command_line(program.hProcess, command) }?;
    trace(b"command ", u32::try_from(command.len()).unwrap_or(0));
    let system = subsystem(image)?;
    trace(b"subsystem ", u32::from(system));
    if !v7_defterm::takes(system, image, v7_defterm::terminated(&config.exclude)) {
        return None;
    }
    let exe = v7_defterm::terminated(&config.exe);
    let arguments = v7_defterm::terminated(&config.arguments);
    let mut terminated_exe = [0_u16; 521];
    terminated_exe.get_mut(..exe.len())?.copy_from_slice(exe);
    v7_defterm::agent_command(exe, image, command, arguments, line)?;
    // SAFETY: STARTUPINFOEXW is plain data; a hidden console, no busy
    // cursor, and the caller's attribute list when it gave one.
    let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
    // The size follows the extended flag, so the two always agree.
    let agent_flags = v7_defterm::agent_flags(start.flags, !start.attribute_list.is_null());
    startup.StartupInfo.cb =
        u32::try_from(if agent_flags & flags::EXTENDED_STARTUPINFO_PRESENT == 0 {
            size_of::<STARTUPINFOW>()
        } else {
            size_of::<STARTUPINFOEXW>()
        })
        .ok()?;
    startup.StartupInfo.lpDesktop = start.desktop;
    startup.StartupInfo.dwFlags = flags::STARTF_USESHOWWINDOW | flags::STARTF_FORCEOFFFEEDBACK;
    startup.StartupInfo.wShowWindow = 0;
    startup.lpAttributeList = start.attribute_list;
    // SAFETY: PROCESS_INFORMATION is plain data, filled on success.
    let mut agent: PROCESS_INFORMATION = unsafe { zeroed() };
    // SAFETY: The caller's environment, directory, attributes and
    // inheritance; our own terminated strings.
    let created = unsafe {
        patch::function::<CreateW>(CREATE_PROCESS_W)(
            terminated_exe.as_ptr(),
            line.as_mut_ptr(),
            start.attributes.0,
            start.attributes.1,
            start.inherit,
            agent_flags,
            start.environment,
            start.directory,
            &raw const startup.StartupInfo,
            &raw mut agent,
        )
    } != 0;
    // SAFETY: Thread-local read.
    trace(
        b"agent error ",
        if created {
            0
        } else {
            unsafe { windows_sys::Win32::Foundation::GetLastError() }
        },
    );
    created.then_some(agent)
}

fn image_path(process: HANDLE, output: &mut [u16]) -> Option<&[u16]> {
    let mut length = u32::try_from(output.len()).ok()?;
    // SAFETY: Bounded output; the handle has query access.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            output.as_mut_ptr(),
            &raw mut length,
        )
    } != 0;
    // Keep room for the NUL that `subsystem` needs.
    (ok && (length as usize) < output.len()).then(|| output.get(..length as usize))?
}

/// The image's PE subsystem, from its first 4 KB.
fn subsystem(image: &[u16]) -> Option<u16> {
    let mut path = [0_u16; IMAGE + 1];
    path.get_mut(..image.len())?.copy_from_slice(image);
    // SAFETY: A NUL-terminated path; read-only, sharing everything.
    let file = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut header = [0_u8; 4096];
    let mut count = 0;
    // SAFETY: Bounded buffer; synchronous read of an open file.
    let ok = unsafe { ReadFile(file, header.as_mut_ptr(), 4096, &raw mut count, null_mut()) } != 0;
    // SAFETY: Our handle.
    unsafe { CloseHandle(file) };
    v7_defterm::subsystem(header.get(..count as usize).filter(|_| ok)?)
}

type QueryInformation = unsafe extern "system" fn(HANDLE, u32, *mut c_void, u32, *mut u32) -> i32;

/// The suspended program's exact command line, from its PEB's process
/// parameters (winternl.h: `PEB.ProcessParameters`,
/// `RTL_USER_PROCESS_PARAMETERS.CommandLine`, x64 offsets 0x20 and 0x70).
unsafe fn command_line(process: HANDLE, output: &mut [u16]) -> Option<&[u16]> {
    // SAFETY: ntdll is loaded in every process; NUL-terminated name.
    let query = unsafe {
        GetProcAddress(
            GetModuleHandleW(w!("ntdll.dll")),
            c"NtQueryInformationProcess".as_ptr().cast(),
        )
    }?;
    // SAFETY: NtQueryInformationProcess's documented signature.
    let query: QueryInformation = unsafe { core::mem::transmute(query) };
    // PROCESS_BASIC_INFORMATION: ExitStatus, PebBaseAddress, AffinityMask,
    // BasePriority, UniqueProcessId, InheritedFromUniqueProcessId.
    let mut basic = [0_usize; 6];
    // SAFETY: ProcessBasicInformation (0) into a buffer of its size.
    let status = unsafe {
        query(
            process,
            0,
            basic.as_mut_ptr().cast(),
            u32::try_from(size_of_val(&basic)).ok()?,
            null_mut(),
        )
    };
    let [_, peb, ..] = basic;
    if status < 0 || peb == 0 {
        return None;
    }
    let parameters = remote::<8>(process, peb.checked_add(0x20)?)?;
    let parameters = usize::from_le_bytes(parameters);
    let string = remote::<16>(process, parameters.checked_add(0x70)?)?;
    let [low, high, ..] = string;
    let bytes = usize::from(u16::from_le_bytes([low, high]));
    let mut address = usize::from_le_bytes(string.get(8..16)?.try_into().ok()?);
    // Parameters not yet normalized hold offsets from their own start.
    if address < parameters {
        address = parameters.checked_add(address)?;
    }
    let units = bytes / 2;
    let target = output.get_mut(..units)?;
    let mut count = 0;
    // SAFETY: Bounded local output; the kernel checks the remote range.
    let ok = unsafe {
        ReadProcessMemory(
            process,
            address as *const c_void,
            target.as_mut_ptr().cast(),
            units * 2,
            &raw mut count,
        )
    } != 0;
    (ok && count == units * 2).then_some(&*target)
}

fn remote<const N: usize>(process: HANDLE, address: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    let mut count = 0;
    // SAFETY: Bounded local output; the kernel checks the remote range.
    let ok = unsafe {
        ReadProcessMemory(
            process,
            address as *const c_void,
            bytes.as_mut_ptr().cast(),
            N,
            &raw mut count,
        )
    } != 0;
    (ok && count == N).then_some(bytes)
}
