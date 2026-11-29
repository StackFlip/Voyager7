//! Local crash reports (ADR 0010, `+crash-report`). After [`install`], a Rust
//! panic or an unhandled SEH exception writes
//! `%LOCALAPPDATA%\Voyager7\crash\<id>.txt` and `<id>.dmp`, keeping the newest
//! [`report::KEEP`]. Nothing is ever sent anywhere.
//!
//! voyager7.exe installs it in every role (window, CLI action, Win7 console
//! agent, default-terminal watcher) and voyager7.com in its own process. DLLs
//! injected into other programs (v7-hook, v7-defterm) never install it.
//!
//! The crash path allocates nothing. A new thread with its own stack writes
//! the report, since the crashing thread may have overflowed its stack;
//! dbghelp.dll is loaded from System32 only then. The report is written in
//! stages (header, minidump, backtrace, `+version --full`), so a stage that
//! fails keeps the earlier ones. Windows' own crash handling (WER) still runs
//! afterwards. Fail-fast exits (`__fastfail`, heap corruption) skip
//! unhandled-exception filters, so they leave no report.
use core::ffi::c_void;
use core::fmt::Write;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering::SeqCst};
use v7_core::crash_report::{self as report, Id};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, EXCEPTION_RECORD,
    SetUnhandledExceptionFilter,
};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitThread, GetCurrentProcessId, GetCurrentThreadId, INFINITE, ResumeThread,
    Sleep, WaitForSingleObject,
};

#[cfg(feature = "crash-test")]
pub mod test;

/// The report thread's stack: the backtrace and text buffers live there.
const WORKER_STACK_BYTES: usize = 1 << 20;
/// How long a report thread may take to start before the crashing thread
/// writes the report itself (a thread start waits for the loader lock).
const WORKER_START_MS: u32 = 3_000;
/// How long the whole report may take; then Windows' handling goes on.
const REPORT_MS: u32 = 90_000;
/// How long `voyager7 +version --full` may run for the report.
const VERSION_MS: u32 = 20_000;
const FRAMES_MAX: usize = 48;
const TEXT_BYTES: usize = 8_192;
/// Report files `+crash-report` lists at most.
const LISTED_MAX: usize = 1_000;
/// Report files looked at when pruning; more than this many are left alone.
const FILES_MAX: usize = 64;

static FACTS: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static FACTS_LENGTH: AtomicUsize = AtomicUsize::new(0);
/// A crash is being reported; later crashes on other threads wait for it.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The report is being written (by the report thread or the crashing one).
static CLAIMED: AtomicBool = AtomicBool::new(false);
static WORKER: AtomicU32 = AtomicU32::new(0);

/// Write a report for every later crash in this process. `facts` names the
/// build (version, commit, mode) for the report's first lines.
pub fn install(facts: &'static str) {
    FACTS_LENGTH.store(facts.len(), SeqCst);
    FACTS.store(facts.as_ptr().cast_mut(), SeqCst);
    // SAFETY: The filter is a static function with the required ABI.
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
    }
    report_callback_exceptions();
    #[cfg(feature = "crash-test")]
    test::startup();
}

fn facts() -> Option<&'static str> {
    let pointer = FACTS.load(SeqCst);
    if pointer.is_null() {
        return None;
    }
    // SAFETY: `install` stored a `&'static str`'s pointer and length.
    let bytes = unsafe { core::slice::from_raw_parts(pointer, FACTS_LENGTH.load(SeqCst)) };
    core::str::from_utf8(bytes).ok()
}

/// The saved reports (`<id>.txt` files), for `+crash-report`. Not the crash
/// path: this allocates.
#[must_use]
pub fn reports() -> alloc::vec::Vec<report::Entry> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, FindNextFileW};
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let mut entries = alloc::vec::Vec::new();
    let mut path = Path::empty();
    if !path.directory() {
        return entries;
    }
    path.push("*.txt");
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // SAFETY: Plain structs filled by the calls; the search handle is closed.
    unsafe {
        let mut now = core::mem::zeroed();
        GetSystemTimeAsFileTime(&raw mut now);
        let mut data = core::mem::zeroed();
        let find = FindFirstFileW(path.as_ptr(), &raw mut data);
        if find == INVALID_HANDLE_VALUE {
            return entries;
        }
        for _ in 0..LISTED_MAX {
            let length = data.cFileName.iter().position(|u| *u == 0).unwrap_or(0);
            let name = alloc::string::String::from_utf16_lossy(
                data.cFileName.get(..length).unwrap_or_default(),
            );
            let (mut utc, mut local): (SYSTEMTIME, SYSTEMTIME) =
                (core::mem::zeroed(), core::mem::zeroed());
            if let Some(id) = report::file_id(&name)
                && FileTimeToSystemTime(&raw const data.ftLastWriteTime, &raw mut utc) != 0
                && SystemTimeToTzSpecificLocalTime(null(), &raw const utc, &raw mut local) != 0
            {
                let age = ticks(now).checked_sub(ticks(data.ftLastWriteTime));
                entries.push(report::Entry {
                    id: id.into(),
                    written: [
                        local.wYear,
                        local.wMonth,
                        local.wDay,
                        local.wHour,
                        local.wMinute,
                        local.wSecond,
                    ],
                    age_seconds: age.map(|ticks| ticks / 10_000_000),
                });
            }
            if FindNextFileW(find, &raw mut data) == 0 {
                break;
            }
        }
        FindClose(find);
    }
    entries
}

/// 64-bit Windows 7 runs window procedures that the kernel calls back
/// with an exception filter that ignores exceptions; turn it off so a crash
/// there is reported too (`SetProcessUserModeExceptionPolicy`, KB976038).
fn report_callback_exceptions() {
    const PROCESS_CALLBACK_FILTER_ENABLED: u32 = 1;
    type Get = unsafe extern "system" fn(*mut u32) -> i32;
    type Set = unsafe extern "system" fn(u32) -> i32;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    // SAFETY: kernel32 is always loaded; the looked-up functions have
    // these documented signatures; missing ones are skipped.
    unsafe {
        let kernel = GetModuleHandleW(windows_sys::core::w!("kernel32.dll"));
        let get = GetProcAddress(kernel, c"GetProcessUserModeExceptionPolicy".as_ptr().cast());
        let set = GetProcAddress(kernel, c"SetProcessUserModeExceptionPolicy".as_ptr().cast());
        if let (Some(get), Some(set)) = (get, set) {
            let get: Get = core::mem::transmute(get);
            let set: Set = core::mem::transmute(set);
            let mut flags = 0;
            if get(&raw mut flags) != 0 {
                set(flags & !PROCESS_CALLBACK_FILTER_ENABLED);
            }
        }
    }
}

/// What crashed, for the report thread.
struct Crash<'a> {
    thread: u32,
    pointers: *const EXCEPTION_POINTERS,
    panic: Option<Panic<'a>>,
}
struct Panic<'a> {
    message: &'a str,
    location: Option<(&'a str, u32, u32)>,
}

/// `RtlCaptureContext` needs a 16-byte aligned `CONTEXT`.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// The panic handler's report, before it ends the process.
pub(crate) fn panic(info: &core::panic::PanicInfo<'_>) {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureContext;
    if facts().is_none() {
        return;
    }
    // Only a literal message: formatting one with arguments would keep every
    // panic site's Debug and Display code in the executable (about 230 KB).
    let message = info
        .message()
        .as_str()
        .unwrap_or("(message with arguments)");
    // SAFETY: CONTEXT and EXCEPTION_RECORD are plain data; zero is valid.
    let mut context: Aligned = unsafe { core::mem::zeroed() };
    // SAFETY: The context is aligned and writable.
    unsafe { RtlCaptureContext(&raw mut context.0) };
    let mut record = EXCEPTION_RECORD {
        ExceptionCode: report::PANIC_CODE.cast_signed(),
        ExceptionFlags: windows_sys::Win32::System::SystemServices::EXCEPTION_NONCONTINUABLE,
        ExceptionAddress: core::ptr::with_exposed_provenance_mut(
            usize::try_from(context.0.Rip).unwrap_or(0),
        ),
        ..EXCEPTION_RECORD::default()
    };
    let pointers = EXCEPTION_POINTERS {
        ExceptionRecord: &raw mut record,
        ContextRecord: &raw mut context.0,
    };
    handle(&Crash {
        // SAFETY: No arguments.
        thread: unsafe { GetCurrentThreadId() },
        pointers: &raw const pointers,
        panic: Some(Panic {
            message,
            location: info.location().map(|l| (l.file(), l.line(), l.column())),
        }),
    });
}

unsafe extern "system" fn filter(pointers: *const EXCEPTION_POINTERS) -> i32 {
    handle(&Crash {
        // SAFETY: No arguments.
        thread: unsafe { GetCurrentThreadId() },
        pointers,
        panic: None,
    });
    EXCEPTION_CONTINUE_SEARCH
}

/// Report `crash` from a new thread, waiting for it.
fn handle(crash: &Crash<'_>) {
    const CREATE_SUSPENDED: u32 = 4;
    const STACK_SIZE_PARAM_IS_A_RESERVATION: u32 = 0x1_0000;
    const WAIT_TIMEOUT: u32 = 258;
    if facts().is_none() {
        return;
    }
    // SAFETY: No arguments.
    let thread = unsafe { GetCurrentThreadId() };
    if ACTIVE.swap(true, SeqCst) {
        // SAFETY: Ends only this thread; the report that crashed is
        // abandoned, a crash elsewhere waits for the first report.
        unsafe {
            if WORKER.load(SeqCst) == thread {
                ExitThread(1);
            }
            Sleep(INFINITE);
        }
        return;
    }
    let mut id = 0;
    // SAFETY: `crash` outlives the thread: this function waits for it, and
    // a thread still running after the wait dies with the process.
    let worker = unsafe {
        CreateThread(
            null(),
            WORKER_STACK_BYTES,
            Some(work),
            core::ptr::from_ref(crash).cast(),
            CREATE_SUSPENDED | STACK_SIZE_PARAM_IS_A_RESERVATION,
            &raw mut id,
        )
    };
    if worker.is_null() {
        write(crash);
        return;
    }
    WORKER.store(id, SeqCst);
    // SAFETY: The handle is live until closed below.
    unsafe {
        ResumeThread(worker);
        if WaitForSingleObject(worker, WORKER_START_MS) == WAIT_TIMEOUT {
            if CLAIMED.load(SeqCst) {
                WaitForSingleObject(worker, REPORT_MS);
            } else {
                write(crash);
            }
        }
        CloseHandle(worker);
    }
}

unsafe extern "system" fn work(context: *mut c_void) -> u32 {
    // SAFETY: `handle` passes a `Crash` that outlives this thread's work.
    let crash = unsafe { &*context.cast::<Crash<'_>>() };
    write(crash);
    0
}

/// Write the report once, whichever thread gets here first.
fn write(crash: &Crash<'_>) {
    if CLAIMED.swap(true, SeqCst) {
        return;
    }
    let time = local_time();
    // SAFETY: No arguments.
    let process = unsafe { GetCurrentProcessId() };
    let mut id = Text::<32>::new();
    let _ = report::write_id(&mut id, time, process);
    let mut path = Path::empty();
    if !path.directory() {
        return;
    }
    let base = path.length;
    path.push(id.as_str());
    path.push(".txt");
    let Some(file) = File::create(&path) else {
        return;
    };
    let mut text = Text::<TEXT_BYTES>::new();
    header(&mut text, crash, id.as_str(), time, process);
    file.write(text.as_bytes());
    path.truncate(base);
    path.push(id.as_str());
    path.push(".dmp");
    text.clear();
    match dump(&path, crash) {
        Ok(()) => {
            let _ = write!(text, "Minidump : {}.dmp\r\n", id.as_str());
        }
        Err(error) => {
            let _ = write!(text, "Minidump : not written (Windows error {error})\r\n");
        }
    }
    file.write(text.as_bytes());
    text.clear();
    // SAFETY: The pointers came from Windows or the panic handler.
    if let Some(context) = unsafe {
        crash
            .pointers
            .as_ref()
            .and_then(|p| p.ContextRecord.as_ref())
    } {
        backtrace(&mut text, context);
        file.write(text.as_bytes());
    }
    version(&file);
    drop(file);
    path.truncate(base);
    prune(&mut path, base);
    crate::trace(format_args!("crashed; report {}", id.as_str()));
}

/// The report's first lines: the build, this process and what happened.
fn header(out: &mut impl Write, crash: &Crash<'_>, id: &str, time: [u16; 6], process: u32) {
    let [year, month, day, hour, minute, second] = time;
    let _ = write!(
        out,
        "Voyager7 crash report {id}\r\n{}\r\n\r\n\
         Time     : {year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} (local)\r\n\
         Process  : ",
        facts().unwrap_or_default()
    );
    let mut name = [0_u16; 520];
    // SAFETY: Writable bounded buffer; null names this executable.
    let length = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            null_mut(),
            name.as_mut_ptr(),
            520,
        )
    } as usize;
    let mut path = Text::<1100>::new();
    write_wide(&mut path, name.get(..length).unwrap_or_default());
    let _ = report::write_masked(out, path.as_str());
    let _ = write!(
        out,
        " (process {process}, thread {})\r\nRole     : {}\r\nWindows  : ",
        crash.thread,
        role(&mut Text::<64>::new())
    );
    windows_version(out);
    let _ = out.write_str("\r\nCrash    : ");
    describe(out, crash);
    let _ = out.write_str("\r\n");
}

/// What happened, in one line.
fn describe(out: &mut impl Write, crash: &Crash<'_>) {
    if let Some(panic) = &crash.panic {
        let _ = out.write_str("panic");
        if let Some((file, line, column)) = panic.location {
            let _ = write!(out, " at {file}:{line}:{column}");
        }
        let _ = write!(out, ": {}", panic.message);
        return;
    }
    // SAFETY: Windows passes valid exception pointers to the filter.
    let Some(record) = (unsafe {
        crash
            .pointers
            .as_ref()
            .and_then(|p| p.ExceptionRecord.as_ref())
    }) else {
        let _ = out.write_str("unknown exception");
        return;
    };
    let code = record.ExceptionCode.cast_unsigned();
    let _ = write!(out, "{} (0x{code:08X})", report::exception_name(code));
    if code == 0xC000_0005 && record.NumberParameters >= 2 {
        let [kind, address, ..] = record.ExceptionInformation;
        let _ = write!(out, " {} 0x{address:016X}", report::access_name(kind));
    }
    let _ = out.write_str(" at ");
    module_offset(out, record.ExceptionAddress as u64);
}

/// The first argument when it names an action or a helper role (never the
/// rest of the command line, which may hold private paths or commands).
fn role(buffer: &mut Text<64>) -> &str {
    const QUOTE: u16 = 34;
    const SPACE: u16 = 32;
    let line = command_line();
    // Skip the executable, which may be quoted and contain spaces.
    let after = if line.first() == Some(&QUOTE) {
        line.iter()
            .skip(1)
            .position(|u| *u == QUOTE)
            .map(|end| end + 2)
    } else {
        line.iter().position(|u| *u == SPACE)
    };
    let rest = after
        .and_then(|start| line.get(start..))
        .unwrap_or_default();
    let word = rest
        .split(|u| *u == SPACE)
        .find(|w| !w.is_empty())
        .unwrap_or_default();
    // "+action", or a helper Voyager7 starts ("--v7-console-agent"); only
    // its name, not a value. Anything else is a terminal window.
    if word.first() == Some(&u16::from(b'+')) || word.starts_with(&[45, 45, 118, 55, 45]) {
        write_wide(buffer, word.get(..32).unwrap_or(word));
        let name = buffer.as_str();
        return name.split_once('=').map_or(name, |(key, _)| key);
    }
    "terminal"
}

fn command_line() -> &'static [u16] {
    // SAFETY: Windows owns the NUL-terminated command line for the process lifetime.
    unsafe {
        let command = windows_sys::Win32::System::Environment::GetCommandLineW();
        if command.is_null() {
            return &[];
        }
        let mut length = 0;
        while length < 32_767 && *command.add(length) != 0 {
            length += 1;
        }
        core::slice::from_raw_parts(command, length)
    }
}

fn windows_version(out: &mut impl Write) {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    type Get = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
    // SAFETY: ntdll is always loaded; RtlGetVersion fills the sized struct.
    unsafe {
        let ntdll = GetModuleHandleW(windows_sys::core::w!("ntdll.dll"));
        let Some(get) = GetProcAddress(ntdll, c"RtlGetVersion".as_ptr().cast()) else {
            return;
        };
        let get: Get = core::mem::transmute(get);
        let mut info: OSVERSIONINFOW = core::mem::zeroed();
        info.dwOSVersionInfoSize = u32::try_from(size_of::<OSVERSIONINFOW>()).unwrap_or(0);
        if get(&raw mut info) == 0 {
            let _ = write!(
                out,
                "{}.{}.{}",
                info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
            );
        }
    }
}

/// `module.dll+0x1234` for a code address, or the bare address.
fn module_offset(out: &mut impl Write, address: u64) {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    let mut module = null_mut();
    let mut name = [0_u16; 260];
    // SAFETY: FROM_ADDRESS takes any address; the buffer bounds the name.
    let length = unsafe {
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            core::ptr::with_exposed_provenance(usize::try_from(address).unwrap_or(0)),
            &raw mut module,
        ) == 0
        {
            0
        } else {
            GetModuleFileNameW(module, name.as_mut_ptr(), 260) as usize
        }
    };
    let name = name.get(..length).unwrap_or_default();
    if name.is_empty() {
        let _ = write!(out, "0x{address:016X}");
        return;
    }
    let start = name
        .iter()
        .rposition(|unit| *unit == u16::from(b'\\'))
        .map_or(0, |i| i + 1);
    write_wide(out, name.get(start..).unwrap_or_default());
    let offset = address.wrapping_sub(module as u64);
    let _ = write!(out, "+0x{offset:X}");
}

/// The crashed thread's frames, unwound from its context with the x64
/// unwind tables.
fn backtrace(out: &mut impl Write, context: &CONTEXT) {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER,
    };
    let _ =
        out.write_str("\r\nBacktrace (module+offset; the minidump has every thread's stack):\r\n");
    let mut context = Aligned(*context);
    for index in 0..FRAMES_MAX {
        let pc = context.0.Rip;
        if pc == 0 {
            break;
        }
        let _ = write!(out, "  {index:2}  ");
        module_offset(out, pc);
        let _ = out.write_str("\r\n");
        let mut base = 0;
        // SAFETY: Looks up unwind data by address; null history is allowed.
        let function = unsafe { RtlLookupFunctionEntry(pc, &raw mut base, null_mut()) };
        if function.is_null() {
            // A leaf function: its return address is on top of the stack.
            let Some(next) = read_stack(context.0.Rsp) else {
                break;
            };
            context.0.Rip = next;
            context.0.Rsp = context.0.Rsp.wrapping_add(8);
        } else {
            let mut data = null_mut();
            let mut frame = 0;
            // SAFETY: The function entry belongs to `base`; the context is
            // this copy. A corrupt stack can fault here: the report thread
            // then ends and the earlier stages stay written.
            unsafe {
                RtlVirtualUnwind(
                    UNW_FLAG_NHANDLER,
                    base,
                    pc,
                    function,
                    &raw mut context.0,
                    &raw mut data,
                    &raw mut frame,
                    null_mut(),
                );
            }
        }
    }
}

/// The 8 bytes at a stack address, if the memory is committed and readable.
fn read_stack(address: u64) -> Option<u64> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    let pointer: *const u64 = core::ptr::with_exposed_provenance(usize::try_from(address).ok()?);
    if !pointer.is_aligned() {
        return None;
    }
    // SAFETY: Plain struct filled by the call.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { core::mem::zeroed() };
    // SAFETY: VirtualQuery accepts any address.
    let size = unsafe { VirtualQuery(pointer.cast(), &raw mut info, size_of_val(&info)) };
    let end = (info.BaseAddress as usize).checked_add(info.RegionSize)?;
    if size == 0
        || info.State != MEM_COMMIT
        || info.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0
        || pointer as usize + 8 > end
    {
        return None;
    }
    // SAFETY: Checked above: aligned, committed and readable.
    Some(unsafe { pointer.read_volatile() })
}

/// Write the minidump with `MiniDumpWriteDump` from System32's dbghelp.dll.
fn dump(path: &Path, crash: &Crash<'_>) -> Result<(), u32> {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        MINIDUMP_EXCEPTION_INFORMATION, MINIDUMP_TYPE, MiniDumpNormal,
        MiniDumpWithIndirectlyReferencedMemory, MiniDumpWithThreadInfo,
        MiniDumpWithUnloadedModules,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    type Write = unsafe extern "system" fn(
        HANDLE,
        u32,
        HANDLE,
        MINIDUMP_TYPE,
        *const MINIDUMP_EXCEPTION_INFORMATION,
        *const c_void,
        *const c_void,
    ) -> i32;
    let mut library = Path::empty();
    if !library.system("\\dbghelp.dll") {
        return Err(3);
    }
    // SAFETY: A full System32 path; the module stays loaded (the process is ending).
    let write: Write = unsafe {
        let module = LoadLibraryW(library.as_ptr());
        let address = GetProcAddress(module, c"MiniDumpWriteDump".as_ptr().cast());
        core::mem::transmute(address.ok_or_else(|| GetLastError())?)
    };
    let file = File::create(path).ok_or_else(|| unsafe { GetLastError() })?;
    let information = MINIDUMP_EXCEPTION_INFORMATION {
        ThreadId: crash.thread,
        ExceptionPointers: crash.pointers.cast_mut(),
        ClientPointers: 0,
    };
    let detailed = MiniDumpWithIndirectlyReferencedMemory
        | MiniDumpWithThreadInfo
        | MiniDumpWithUnloadedModules;
    for kind in [detailed, MiniDumpNormal] {
        // SAFETY: Live process, file and exception information; no callbacks.
        let written = unsafe {
            write(
                windows_sys::Win32::System::Threading::GetCurrentProcess(),
                GetCurrentProcessId(),
                file.0,
                kind,
                &raw const information,
                null(),
                null(),
            ) != 0
        };
        if written {
            return Ok(());
        }
        file.rewind();
    }
    // SAFETY: Reads this thread's last error.
    let error = unsafe { GetLastError() };
    drop(file);
    path.delete();
    Err(error)
}

/// Append `voyager7 +version --full`, run as a new process: this one may be
/// too broken to gather it. Skipped in that process itself.
fn version(file: &File) {
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Pipes::CreatePipe;
    if role(&mut Text::<64>::new()) == "+version" {
        return;
    }
    let mut command = Path::empty();
    if !command.version_command() {
        return;
    }
    #[cfg(feature = "crash-test")]
    test::disarm();
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let (mut read, mut write) = (null_mut(), null_mut());
    // SAFETY: Output handles are written by the call and closed below.
    if unsafe {
        CreatePipe(
            &raw mut read,
            &raw mut write,
            &raw const attributes,
            1 << 16,
        )
    } == 0
    {
        return;
    }
    let read = File(read);
    // SAFETY: Live handle owned by `read`.
    unsafe { SetHandleInformation(read.0, HANDLE_FLAG_INHERIT, 0) };
    let ran = run(&mut command, write);
    // SAFETY: This process's copy of the child's output handle.
    unsafe { CloseHandle(write) };
    if ran {
        file.write(b"\r\nvoyager7 +version --full:\r\n\r\n");
        copy_lines(&read, file);
    }
}

/// Run `command` with `output` as its stdout and stderr, at most
/// [`VERSION_MS`].
fn run(command: &mut Path, output: HANDLE) -> bool {
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
        TerminateProcess,
    };
    // SAFETY: Plain structs; the command buffer is writable and terminated.
    unsafe {
        let mut startup: STARTUPINFOW = core::mem::zeroed();
        startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or(0);
        startup.dwFlags = STARTF_USESTDHANDLES;
        startup.hStdOutput = output;
        startup.hStdError = output;
        let mut process: PROCESS_INFORMATION = core::mem::zeroed();
        if CreateProcessW(
            null(),
            command.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_NO_WINDOW,
            null(),
            null(),
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            return false;
        }
        if WaitForSingleObject(process.hProcess, VERSION_MS) != 0 {
            TerminateProcess(process.hProcess, 1);
        }
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    true
}

/// Copy what the child wrote, with CRLF line ends for Notepad.
fn copy_lines(read: &File, file: &File) {
    use windows_sys::Win32::Storage::FileSystem::ReadFile;
    let mut input = [0_u8; 2048];
    let mut output = [0_u8; 4096];
    let mut previous = 0;
    for _ in 0..64 {
        let mut count = 0;
        // SAFETY: Bounded writable buffer; the child has ended or been stopped.
        let ok =
            unsafe { ReadFile(read.0, input.as_mut_ptr(), 2048, &raw mut count, null_mut()) != 0 };
        if !ok || count == 0 {
            return;
        }
        let mut length = 0;
        for byte in input.get(..count as usize).unwrap_or_default() {
            if *byte == b'\n'
                && previous != b'\r'
                && let Some(slot) = output.get_mut(length)
            {
                *slot = b'\r';
                length += 1;
            }
            if let Some(slot) = output.get_mut(length) {
                *slot = *byte;
                length += 1;
            }
            previous = *byte;
        }
        file.write(output.get(..length).unwrap_or_default());
    }
}

/// Remove the oldest reports beyond [`report::KEEP`]. `path` is the folder.
fn prune(path: &mut Path, base: usize) {
    use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, FindNextFileW};
    let mut ids = [Id::EMPTY; FILES_MAX];
    let mut count = 0;
    path.push("*");
    // SAFETY: Plain struct filled by the calls; the search handle is closed.
    unsafe {
        let mut data = core::mem::zeroed();
        let find = FindFirstFileW(path.as_ptr(), &raw mut data);
        if find == INVALID_HANDLE_VALUE {
            return;
        }
        loop {
            let length = data.cFileName.iter().position(|u| *u == 0).unwrap_or(0);
            let mut name = Text::<64>::new();
            write_wide(&mut name, data.cFileName.get(..length).unwrap_or_default());
            if let Some(id) = Id::of_file(name.as_str())
                && let Some(slot) = ids.get_mut(count)
            {
                *slot = id;
                count += 1;
            }
            if count >= FILES_MAX || FindNextFileW(find, &raw mut data) == 0 {
                break;
            }
        }
        FindClose(find);
    }
    for id in report::prune(ids.get_mut(..count).unwrap_or_default(), report::KEEP) {
        for extension in [".txt", ".dmp"] {
            path.truncate(base);
            path.push(id.as_str());
            path.push(extension);
            path.delete();
        }
    }
}

fn local_time() -> [u16; 6] {
    // SAFETY: Plain struct written by the call.
    let time = unsafe {
        let mut time = core::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&raw mut time);
        time
    };
    [
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
    ]
}

/// UTF-16 as UTF-8, without allocating; unpaired surrogates become U+FFFD.
fn write_wide(out: &mut impl Write, units: &[u16]) {
    for c in char::decode_utf16(units.iter().copied()) {
        let _ = out.write_char(c.unwrap_or(char::REPLACEMENT_CHARACTER));
    }
}

/// A fixed-size UTF-8 buffer; text past the end is dropped.
struct Text<const N: usize> {
    bytes: [u8; N],
    length: usize,
}
impl<const N: usize> Text<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            length: 0,
        }
    }
    fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).unwrap_or_default()
    }
    fn clear(&mut self) {
        self.length = 0;
    }
}
impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let mut take = text.len().min(N - self.length);
        while !text.is_char_boundary(take) {
            take -= 1;
        }
        if let (Some(target), Some(source)) = (
            self.bytes.get_mut(self.length..self.length + take),
            text.as_bytes().get(..take),
        ) {
            target.copy_from_slice(source);
            self.length += take;
        }
        Ok(())
    }
}

/// A NUL-terminated UTF-16 path in a fixed buffer.
struct Path {
    units: [u16; 600],
    length: usize,
}
impl Path {
    const fn empty() -> Self {
        Self {
            units: [0; 600],
            length: 0,
        }
    }
    fn push_units(&mut self, units: impl Iterator<Item = u16>) {
        for unit in units {
            // One slot always stays for the NUL.
            if self.length + 1 < self.units.len()
                && let Some(slot) = self.units.get_mut(self.length)
            {
                *slot = unit;
                self.length += 1;
            }
        }
        if let Some(slot) = self.units.get_mut(self.length) {
            *slot = 0;
        }
    }
    fn push(&mut self, text: &str) {
        self.push_units(text.encode_utf16());
    }
    fn truncate(&mut self, length: usize) {
        self.length = length.min(self.length);
        if let Some(slot) = self.units.get_mut(self.length) {
            *slot = 0;
        }
    }
    fn as_ptr(&self) -> *const u16 {
        self.units.as_ptr()
    }
    fn as_mut_ptr(&mut self) -> *mut u16 {
        self.units.as_mut_ptr()
    }
    /// `%LOCALAPPDATA%\Voyager7\crash\`, created; false without it.
    fn directory(&mut self) -> bool {
        use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
        use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
        // SAFETY: The name is NUL terminated; the buffer bounds the write.
        let root = unsafe {
            GetEnvironmentVariableW(
                windows_sys::core::w!("LOCALAPPDATA"),
                self.units.as_mut_ptr(),
                300,
            )
        } as usize;
        if root == 0 || root >= 300 {
            return false;
        }
        self.length = root;
        for part in ["\\Voyager7", "\\", report::DIRECTORY] {
            self.push(part);
            if part != "\\" {
                // SAFETY: NUL-terminated path; an existing directory is fine.
                unsafe { CreateDirectoryW(self.as_ptr(), null()) };
            }
        }
        self.push("\\");
        true
    }
    /// System32 followed by `name`.
    fn system(&mut self, name: &str) -> bool {
        use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
        // SAFETY: The buffer bounds the write.
        let length = unsafe { GetSystemDirectoryW(self.units.as_mut_ptr(), 300) } as usize;
        if length == 0 || length >= 300 {
            return false;
        }
        self.length = length;
        self.push(name);
        true
    }
    /// `"<folder>\voyager7.exe" +version --full`, the folder being this
    /// executable's (voyager7.com's sibling is voyager7.exe).
    fn version_command(&mut self) -> bool {
        let mut name = [0_u16; 520];
        // SAFETY: Writable bounded buffer; null names this executable.
        let length = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
                null_mut(),
                name.as_mut_ptr(),
                520,
            )
        } as usize;
        let Some(name) = name.get(..length).filter(|_| length > 0 && length < 520) else {
            return false;
        };
        let Some(folder) = name.iter().rposition(|unit| *unit == u16::from(b'\\')) else {
            return false;
        };
        self.length = 0;
        self.push("\"");
        self.push_units(name.get(..=folder).unwrap_or_default().iter().copied());
        self.push("voyager7.exe\" +version --full");
        true
    }
    fn delete(&self) {
        // SAFETY: NUL-terminated path.
        unsafe { windows_sys::Win32::Storage::FileSystem::DeleteFileW(self.as_ptr()) };
    }
}

/// An owned file or pipe handle.
struct File(HANDLE);
impl File {
    /// A new file; an existing one is never replaced.
    fn create(path: &Path) -> Option<Self> {
        use windows_sys::Win32::Foundation::GENERIC_WRITE;
        use windows_sys::Win32::Storage::FileSystem::{
            CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ,
        };
        // SAFETY: NUL-terminated path; optional arguments are null.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_READ,
                null(),
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        (handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
    }
    fn write(&self, bytes: &[u8]) {
        use windows_sys::Win32::Storage::FileSystem::WriteFile;
        let mut written = 0;
        // SAFETY: Live handle; the bytes are readable for the call.
        unsafe {
            WriteFile(
                self.0,
                bytes.as_ptr(),
                u32::try_from(bytes.len()).unwrap_or(0),
                &raw mut written,
                null_mut(),
            );
        }
    }
    /// Empty the file and write from its start again.
    fn rewind(&self) {
        use windows_sys::Win32::Storage::FileSystem::{FILE_BEGIN, SetEndOfFile, SetFilePointerEx};
        // SAFETY: Live handle.
        unsafe {
            SetFilePointerEx(self.0, 0, null_mut(), FILE_BEGIN);
            SetEndOfFile(self.0);
        }
    }
}
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: This wrapper owns the live handle.
        unsafe { CloseHandle(self.0) };
    }
}
