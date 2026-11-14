//! Guest harness. All allocations are bounded stack buffers or kernel objects at initialization.
use core::{
    cell::UnsafeCell,
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use v7_hook::{
    initialization::Initialization,
    injector,
    protocol::Kind,
    transport::{Endpoint, Error},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CREATE_ALWAYS, CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
        WriteFile,
    },
    System::{
        Console::{AllocConsole, FreeConsole},
        Environment::GetCommandLineW,
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Threading::{
            CREATE_SUSPENDED, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcessId,
            GetExitCodeProcess, GetProcessTimes, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW,
            WaitForSingleObject,
        },
    },
};

#[path = "suite_throughput.rs"]
mod throughput;

struct Consumer {
    endpoint: UnsafeCell<Endpoint>,
    stop: AtomicBool,
    records: AtomicU64,
    feeds: AtomicU64,
    errors: AtomicU32,
    vt_bytes: AtomicU64,
    uniform_vt: bool,
}
// SAFETY: Only the consumer thread accesses endpoint; remaining fields are atomic. Join precedes Drop.
unsafe impl Sync for Consumer {}
impl Consumer {
    fn new(endpoint: Endpoint) -> Self {
        Self {
            endpoint: UnsafeCell::new(endpoint),
            stop: AtomicBool::new(false),
            records: AtomicU64::new(0),
            feeds: AtomicU64::new(0),
            errors: AtomicU32::new(0),
            vt_bytes: AtomicU64::new(0),
            uniform_vt: false,
        }
    }
}
unsafe extern "system" fn consume(argument: *mut c_void) -> u32 {
    // SAFETY: The parent pins this context and joins the thread before dropping it.
    let context = unsafe { &*argument.cast::<Consumer>() };
    let mut sequence = 0;
    let mut frame_owner = 0;
    let mut frame_byte = 0;
    // Intentional service loop: one bounded queue operation per iteration until the owner requests stop.
    loop {
        assert!(sequence < u64::MAX);
        // SAFETY: This is the only thread accessing the endpoint for the context lifetime.
        match unsafe {
            (&mut *context.endpoint.get()).receive(if context.stop.load(Ordering::Acquire) {
                0
            } else {
                100
            })
        } {
            Ok(Some(record)) => {
                if record.sequence != sequence + 1 {
                    context.errors.fetch_add(1, Ordering::Relaxed);
                }
                sequence = record.sequence;
                if record.kind == Kind::Vt as u32 {
                    if record.boundaries & 1 != 0 {
                        if frame_owner != 0 {
                            context.errors.fetch_add(1, Ordering::Relaxed);
                        }
                        frame_owner = record.process;
                        frame_byte = record.data.first().copied().unwrap_or(0);
                    }
                    if frame_owner != record.process
                        || context.uniform_vt
                            && record
                                .data
                                .iter()
                                .take(record.length as usize)
                                .any(|byte| *byte != frame_byte)
                    {
                        context.errors.fetch_add(1, Ordering::Relaxed);
                    }
                    context
                        .vt_bytes
                        .fetch_add(u64::from(record.length), Ordering::Relaxed);
                    if record.boundaries & 2 != 0 {
                        frame_owner = 0;
                    }
                }
                context.records.fetch_add(1, Ordering::Relaxed);
                if record.kind == Kind::LineFeeds as u32 {
                    context
                        .feeds
                        .fetch_add(u64::from(record.line_feeds), Ordering::Relaxed);
                }
            }
            Ok(None) | Err(Error::Timeout) => {
                // The producer can publish after receive's empty check and
                // before its timed wait returns. Once stop is set all producers
                // have joined, so recheck the committed queue before exiting.
                if context.stop.load(Ordering::Acquire)
                    && unsafe { (&mut *context.endpoint.get()).queued_records() } == Ok(0)
                {
                    if frame_owner != 0 {
                        context.errors.fetch_add(1, Ordering::Relaxed);
                    }
                    return 0;
                }
            }
            Err(_) => {
                context.errors.fetch_add(1, Ordering::Relaxed);
                return 1;
            }
        }
    }
}
struct Report(HANDLE);
impl Report {
    fn new() -> Result<Self, u32> {
        // SAFETY: This file is exclusively our guest directory; share reads for live collection.
        let file = unsafe {
            CreateFileW(
                windows_sys::w!("C:\\v7\\b8\\h8\\results.csv"),
                0x4000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                CREATE_ALWAYS,
                0,
                null_mut(),
            )
        };
        if file == INVALID_HANDLE_VALUE {
            Err(last_error())
        } else {
            Ok(Self(file))
        }
    }
    fn row(&self, kind: &str, mode: &str, block: u32, values: &[u64]) -> Result<(), u32> {
        let mut bytes = [0_u8; 512];
        let mut length = 0;
        append(&mut bytes, &mut length, kind.as_bytes())?;
        append(&mut bytes, &mut length, b",")?;
        append(&mut bytes, &mut length, mode.as_bytes())?;
        number(&mut bytes, &mut length, u64::from(block))?;
        for &value in values {
            number(&mut bytes, &mut length, value)?;
        }
        append(&mut bytes, &mut length, b"\r\n")?;
        let mut written = 0;
        // SAFETY: Synchronous writes use exactly the initialized report prefix.
        if unsafe {
            WriteFile(
                self.0,
                bytes.as_ptr(),
                u32::try_from(length).unwrap_or(0),
                &raw mut written,
                null_mut(),
            )
        } == 0
        {
            return Err(last_error());
        }
        if written as usize != length {
            return Err(2001);
        }
        Ok(())
    }
}
impl Drop for Report {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn append(bytes: &mut [u8], length: &mut usize, text: &[u8]) -> Result<(), u32> {
    let destination = bytes
        .get_mut(*length..*length + text.len())
        .ok_or(2002_u32)?;
    destination.copy_from_slice(text);
    *length += text.len();
    Ok(())
}
fn number(bytes: &mut [u8], length: &mut usize, mut value: u64) -> Result<(), u32> {
    append(bytes, length, b",")?;
    let mut digits = [0; 20];
    let mut count = 0;
    loop {
        *digits.get_mut(count).ok_or(2003_u32)? = u8::try_from(value % 10).unwrap_or(0) + b'0';
        count += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    for digit in digits.iter().take(count).rev() {
        append(bytes, length, &[*digit])?;
    }
    Ok(())
}
fn last_error() -> u32 {
    unsafe { GetLastError() }
}
fn wide<const N: usize>(text: &str) -> Result<([u16; N], usize), u32> {
    let mut output = [0; N];
    let mut length = 0;
    for unit in text.encode_utf16() {
        *output.get_mut(length).ok_or(2004_u32)? = unit;
        length += 1;
    }
    if length >= N {
        return Err(2005);
    }
    Ok((output, length + 1))
}
struct Child {
    process: PROCESS_INFORMATION,
    elapsed_ns: u64,
    cpu_100ns: u64,
}
impl Child {
    fn spawn(command: &str, configuration: Option<&Initialization>) -> Result<Self, u32> {
        // SAFETY: Fully initialized process structures and bounded NUL-terminated command.
        unsafe {
            let (mut command, _) = wide::<1024>(command)?;
            let mut startup: STARTUPINFOW = zeroed();
            startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or(0);
            let mut process: PROCESS_INFORMATION = zeroed();
            if CreateProcessW(
                null(),
                command.as_mut_ptr(),
                null(),
                null(),
                1,
                CREATE_SUSPENDED,
                null(),
                null(),
                &raw const startup,
                &raw mut process,
            ) == 0
            {
                return Err(last_error());
            }
            let child = Self {
                process,
                elapsed_ns: 0,
                cpu_100ns: 0,
            };
            if let Some(configuration) = configuration {
                let (path, length) = wide::<260>("C:\\v7\\b8\\h8\\v7-hook.dll")?;
                let path = path.get(..length).ok_or(2006_u32)?;
                if injector::initialize(
                    process.hProcess,
                    process.dwProcessId,
                    path,
                    "v7-hook.dll",
                    configuration,
                )
                .is_err()
                {
                    return Err(2007);
                }
            }
            if ResumeThread(process.hThread) != 1 {
                return Err(2008);
            }
            Ok(child)
        }
    }
    fn execute(command: &str, configuration: Option<&Initialization>) -> Result<Self, u32> {
        let started = counter();
        let mut child = Self::spawn(command, configuration)?;
        // SAFETY: The process is our live owned child; exit wait precedes time sampling.
        unsafe {
            if WaitForSingleObject(child.process.hProcess, 30000) != 0 {
                return Err(2009);
            }
            child.elapsed_ns = elapsed(counter() - started)?;
            let mut code = 0;
            GetExitCodeProcess(child.process.hProcess, &raw mut code);
            child.cpu_100ns = process_cpu(child.process.hProcess)?;
            if code != 0 {
                return Err(2010 + code.min(100));
            }
        }
        Ok(child)
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        // SAFETY: This owned handle names only our test child. Tear it down on a failed trial.
        unsafe {
            let mut code = 0;
            if GetExitCodeProcess(self.process.hProcess, &raw mut code) != 0 && code == 259 {
                windows_sys::Win32::System::Threading::TerminateProcess(self.process.hProcess, 97);
                WaitForSingleObject(self.process.hProcess, 5000);
            }
            CloseHandle(self.process.hThread);
            CloseHandle(self.process.hProcess);
        }
    }
}
fn counter() -> i64 {
    let mut value = 0;
    unsafe {
        QueryPerformanceCounter(&raw mut value);
    }
    value
}
fn elapsed(ticks: i64) -> Result<u64, u32> {
    let mut frequency = 0;
    unsafe {
        QueryPerformanceFrequency(&raw mut frequency);
    }
    let ticks = u64::try_from(ticks).map_err(|_| 2011_u32)?;
    let frequency = u64::try_from(frequency).map_err(|_| 2012_u32)?;
    if frequency == 0 {
        return Err(2013);
    }
    Ok(ticks.saturating_mul(1_000_000_000) / frequency)
}
fn process_cpu(process: HANDLE) -> Result<u64, u32> {
    // SAFETY: GetProcessTimes writes all four FILETIME outputs for a live owned process handle.
    unsafe {
        let (mut created, mut exited, mut kernel, mut user) =
            (zeroed(), zeroed(), zeroed(), zeroed());
        if GetProcessTimes(
            process,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        ) == 0
        {
            return Err(last_error());
        }
        Ok(
            ((u64::from(kernel.dwHighDateTime) << 32) | u64::from(kernel.dwLowDateTime))
                + ((u64::from(user.dwHighDateTime) << 32) | u64::from(user.dwLowDateTime)),
        )
    }
}
fn sample() -> Result<[u64; 4], u32> {
    // SAFETY: Read only our child workload's completed sample file into bounded storage.
    unsafe {
        let file = CreateFileW(
            windows_sys::w!("C:\\v7\\b8\\h8\\sample.csv"),
            0x8000_0000,
            FILE_SHARE_READ,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return Err(last_error());
        }
        let mut bytes = [0; 160];
        let mut read = 0;
        let result = ReadFile(file, bytes.as_mut_ptr(), 160, &raw mut read, null_mut());
        CloseHandle(file);
        if result == 0 {
            return Err(last_error());
        }
        let mut values = [0_u64; 4];
        let mut index = 0;
        for byte in bytes.iter().take(read as usize) {
            if *byte == b',' {
                index += 1;
                if index == 4 {
                    break;
                }
            } else if byte.is_ascii_digit() {
                let value = values.get_mut(index).ok_or(2014_u32)?;
                *value = value.saturating_mul(10) + u64::from(*byte - b'0');
            } else {
                return Err(2015);
            }
        }
        if index != 4 || values.get(3) != Some(&0) {
            return Err(2016);
        }
        Ok(values)
    }
}
fn micro(report: &Report, configuration: &Initialization) -> Result<(), u32> {
    for block in 0..21 {
        for metric in ["wc1", "wc4096", "wf1", "wf4096", "notice"] {
            for order in 0..2 {
                let hooked = (order + block) % 2 == 1;
                if metric == "notice" && !hooked {
                    continue;
                }
                let mut command = [0_u8; 128];
                let mut length = 0;
                append(
                    &mut command,
                    &mut length,
                    b"C:\\v7\\b8\\h8\\h8-workload.exe ",
                )?;
                append(&mut command, &mut length, metric.as_bytes())?;
                let text = core::str::from_utf8(command.get(..length).ok_or(2017_u32)?)
                    .map_err(|_| 2018_u32)?;
                let child = Child::execute(text, if hooked { Some(configuration) } else { None })?;
                let [ns, calls, bytes, _] = sample()?;
                report.row(
                    metric,
                    if hooked { "ring" } else { "off" },
                    block,
                    &[ns, calls, bytes, child.elapsed_ns, child.cpu_100ns],
                )?;
            }
        }
    }
    Ok(())
}
fn soak(report: &Report, configuration: &Initialization, context: &Consumer) -> Result<(), u32> {
    let before = context.feeds.load(Ordering::Acquire);
    for launch in 0..1000 {
        let child = Child::execute("C:\\v7\\b8\\h8\\h8-child.exe", Some(configuration))?;
        report.row("soak", "ring", launch, &[child.elapsed_ns, child.cpu_100ns])?;
    }
    // The final process exit follows committed publication; allow the consumer's bounded drain.
    for _ in 0..100 {
        if context.feeds.load(Ordering::Acquire) - before == 1000 {
            return Ok(());
        }
        unsafe {
            windows_sys::Win32::System::Threading::Sleep(10);
        }
    }
    Err(2019)
}
pub fn run() -> Result<(), u32> {
    #[cfg(feature = "fault-tests")]
    if command_contains("--query-") {
        return query_fault_child();
    }
    #[cfg(feature = "fault-tests")]
    if command_contains("--vt-death") {
        return vt_death_writer();
    }
    #[cfg(feature = "fault-tests")]
    if command_contains("--vt-") {
        return vt_writer();
    }
    #[cfg(feature = "fault-tests")]
    if command_contains("--abandon") {
        return fault_abandon_child();
    }
    #[cfg(feature = "fault-tests")]
    if command_contains("--listener") {
        return fault_listener_child();
    }
    let report = Report::new()?;
    let result = run_inner(&report);
    report.row(
        "DONE",
        "suite",
        0,
        &[u64::from(result.as_ref().err().copied().unwrap_or(0))],
    )?;
    result
}
fn run_inner(report: &Report) -> Result<(), u32> {
    let previous_hosts = throughput::hosts()?;
    // SAFETY: This scheduled task creates and owns its own console, never the owner's existing one.
    unsafe {
        FreeConsole();
        if AllocConsole() == 0 {
            return Err(last_error());
        }
        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
            windows_sys::Win32::System::Console::GetConsoleWindow(),
            0,
        );
    }
    #[cfg(feature = "fault-tests")]
    if command_contains("fault") {
        return run_faults(report);
    }
    let host = throughput::dedicated(&previous_hosts)?;
    let (listener, names) = Endpoint::listen().map_err(|_| 2020_u32)?;
    let identity = listener.allocate_buffer().ok_or(2021_u32)?;
    let _ = listener.set_active_buffer(identity);
    let mut configuration =
        Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
    configuration.inherited_modes = [1; 2];
    configuration.inherited_buffers = [identity; 2];
    let context = core::pin::pin!(Consumer::new(listener));
    let context = context.as_ref().get_ref();
    // SAFETY: The context is pinned until the consumer thread has joined.
    let thread = unsafe {
        CreateThread(
            null(),
            0,
            Some(consume),
            core::ptr::from_ref(context).cast_mut().cast(),
            0,
            null_mut(),
        )
    };
    if thread.is_null() {
        return Err(last_error());
    }
    let is_soak = command_contains("soak");
    let result = if is_soak {
        soak(report, &configuration, context)
    } else if command_contains("throughput") {
        throughput::run(report, &configuration, host.handle())
    } else {
        micro(report, &configuration)
    };
    context.stop.store(true, Ordering::Release);
    // SAFETY: Join before the pinned endpoint context is destroyed.
    unsafe {
        if WaitForSingleObject(thread, 5000) != 0 {
            ExitProcess(98);
        }
        CloseHandle(thread);
    }
    report.row(
        "COUNTS",
        "suite",
        0,
        &[
            context.records.load(Ordering::Acquire),
            context.feeds.load(Ordering::Acquire),
            u64::from(context.errors.load(Ordering::Acquire)),
        ],
    )?;
    if context.errors.load(Ordering::Acquire) != 0 {
        return Err(2022);
    }
    result
}

fn command_contains(needle: &str) -> bool {
    // SAFETY: Windows owns this NUL-terminated command line, bounded to 32767 UTF-16 units.
    unsafe {
        let command = GetCommandLineW();
        let mut length = 0;
        while length < 32767 && *command.add(length) != 0 {
            length += 1;
        }
        let command = core::slice::from_raw_parts(command, length);
        command
            .windows(needle.len())
            .any(|part| part.iter().copied().eq(needle.encode_utf16()))
    }
}
#[cfg(feature = "fault-tests")]
fn write_configuration(configuration: &Initialization) -> Result<(), u32> {
    // SAFETY: Initialization is pointer-free and its layout has explicit integer fields.
    unsafe {
        let file = CreateFileW(
            windows_sys::w!("C:\\v7\\b8\\h8\\configuration.bin"),
            0x4000_0000,
            FILE_SHARE_READ,
            null(),
            CREATE_ALWAYS,
            0,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return Err(last_error());
        }
        let mut written = 0;
        let result = WriteFile(
            file,
            core::ptr::from_ref(configuration).cast(),
            u32::try_from(size_of::<Initialization>()).unwrap_or(0),
            &raw mut written,
            null_mut(),
        );
        CloseHandle(file);
        if result == 0 || written as usize != size_of::<Initialization>() {
            return Err(2100);
        }
    }
    Ok(())
}
#[cfg(feature = "fault-tests")]
fn read_configuration() -> Result<Initialization, u32> {
    // SAFETY: This file contains the fixed-size, initialized argument written by our parent.
    unsafe {
        let file = CreateFileW(
            windows_sys::w!("C:\\v7\\b8\\h8\\configuration.bin"),
            0x8000_0000,
            FILE_SHARE_READ,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return Err(last_error());
        }
        let mut configuration = Initialization::new(0, [[0; 64]; 4]);
        let mut read = 0;
        let result = ReadFile(
            file,
            (&raw mut configuration).cast(),
            u32::try_from(size_of::<Initialization>()).unwrap_or(0),
            &raw mut read,
            null_mut(),
        );
        CloseHandle(file);
        if result == 0 || read as usize != size_of::<Initialization>() {
            return Err(2101);
        }
        Ok(configuration)
    }
}
#[cfg(feature = "fault-tests")]
fn terminated(name: &[u16]) -> &[u16] {
    name.iter()
        .position(|unit| *unit == 0)
        .and_then(|end| name.get(..=end))
        .unwrap_or(&[])
}
#[cfg(feature = "fault-tests")]
fn open_configuration(configuration: &Initialization) -> Result<Endpoint, u32> {
    let mut names = configuration.names.iter();
    let mapping = names.next().ok_or(2102_u32)?;
    let mutex = names.next().ok_or(2103_u32)?;
    let data = names.next().ok_or(2104_u32)?;
    let capacity = names.next().ok_or(2105_u32)?;

    Endpoint::open(
        &v7_hook::transport::Names {
            mapping: terminated(mapping),
            mutex: terminated(mutex),
            data: terminated(data),
            capacity: terminated(capacity),
        },
        configuration.listener_pid,
    )
    .map_err(|_| 2106)
}
#[cfg(feature = "fault-tests")]
fn fault_abandon_child() -> Result<(), u32> {
    let configuration = read_configuration()?;
    let mut endpoint = open_configuration(&configuration)?;
    match endpoint.abandon_for_test() {
        Ok(never) => match never {},
        Err(_) => Err(2107),
    }
}
#[cfg(feature = "fault-tests")]
fn fault_listener_child() -> Result<(), u32> {
    let (listener, names) = Endpoint::listen().map_err(|_| 2108_u32)?;
    let identity = listener.allocate_buffer().ok_or(2109_u32)?;
    let _ = listener.set_active_buffer(identity);
    let mut configuration =
        Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
    configuration.bind_standard_output(identity);
    write_configuration(&configuration)?;
    // Keep only our disposable listener alive; the test parent terminates its owned process handle.
    unsafe {
        windows_sys::Win32::System::Threading::Sleep(30000);
    }
    Ok(())
}
#[cfg(feature = "fault-tests")]
fn run_faults(report: &Report) -> Result<(), u32> {
    incompatible_mapping(report)?;
    abandoned_writer(report)?;
    listener_death(report)?;
    query_failures(report)?;
    resize_race(report)?;
    vt_concurrent(report)
}
#[cfg(feature = "fault-tests")]
fn query_fault_child() -> Result<(), u32> {
    use windows_sys::Win32::System::{
        Console::{
            CONSOLE_SCREEN_BUFFER_INFO, CONSOLE_SCREEN_BUFFER_INFOEX, GetConsoleScreenBufferInfo,
            GetConsoleScreenBufferInfoEx, GetStdHandle, STD_OUTPUT_HANDLE,
        },
        Threading::{OpenEventW, PROCESS_SYNCHRONIZE},
    };
    let configuration = read_configuration()?;
    let name = gate_name(&configuration)?;
    // SAFETY: The parent owns the gate and this child owns its standard console handle.
    unsafe {
        let gate = OpenEventW(PROCESS_SYNCHRONIZE, 0, name.as_ptr());
        if gate.is_null() {
            return Err(2180);
        }
        let waited = WaitForSingleObject(gate, 5000);
        CloseHandle(gate);
        if waited != 0 {
            return Err(2181);
        }
        let expected = if command_contains("--query-closed") {
            109
        } else {
            1460
        };
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
        if GetConsoleScreenBufferInfo(output, &raw mut info) != 0 || GetLastError() != expected {
            return Err(2182);
        }
        let mut extended: CONSOLE_SCREEN_BUFFER_INFOEX = zeroed();
        extended.cbSize = u32::try_from(size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>()).unwrap_or(0);
        if GetConsoleScreenBufferInfoEx(output, &raw mut extended) != 0
            || GetLastError() != expected
        {
            return Err(2183);
        }
        // Native validation must still win over a failed observer transport.
        if GetConsoleScreenBufferInfo(INVALID_HANDLE_VALUE, &raw mut info) != 0
            || GetLastError() != 6
        {
            return Err(2184);
        }
    }
    Ok(())
}
#[cfg(feature = "fault-tests")]
fn query_failures(report: &Report) -> Result<(), u32> {
    for closed in [false, true] {
        let (listener, names) = Endpoint::listen().map_err(|_| 2185_u32)?;
        listener.enable_integration();
        let identity = listener.allocate_buffer().ok_or(2186_u32)?;
        if !listener.set_active_buffer(identity) || !listener.set_output_mode(identity, true, false)
        {
            return Err(2187);
        }
        let mut configuration =
            Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
        configuration.inherited_modes = [3; 2];
        configuration.inherited_buffers = [identity; 2];
        write_configuration(&configuration)?;
        let name = gate_name(&configuration)?;
        let security = v7_hook::security::UserSecurity::current().map_err(|_| 2188_u32)?;
        // SAFETY: The fresh protected gate releases only this fixture's child.
        let gate = unsafe {
            windows_sys::Win32::System::Threading::CreateEventW(
                &security.attributes(),
                1,
                0,
                name.as_ptr(),
            )
        };
        if gate.is_null() {
            return Err(last_error());
        }
        let result = (|| {
            let command = if closed {
                "C:\\v7\\b8\\h8\\h8_suite.exe --query-closed"
            } else {
                "C:\\v7\\b8\\h8\\h8_suite.exe --query-timeout"
            };
            let child = Child::spawn(command, Some(&configuration))?;
            let started = counter();
            // Retain a live, unanswered transport for timeout; close it before releasing the other child.
            let listener = if closed {
                drop(listener);
                None
            } else {
                Some(listener)
            };
            // SAFETY: The gate and process handles remain owned through this bounded wait.
            unsafe {
                windows_sys::Win32::System::Threading::SetEvent(gate);
                if WaitForSingleObject(child.process.hProcess, 5000) != 0 {
                    return Err(2189);
                }
                let mut code = 0;
                if GetExitCodeProcess(child.process.hProcess, &raw mut code) == 0 || code != 0 {
                    return Err(2190 + code.min(100));
                }
            }
            let duration = elapsed(counter() - started)?;
            drop(listener);
            report.row(
                if closed {
                    "query_closed"
                } else {
                    "query_timeout"
                },
                "pass",
                0,
                &[duration],
            )
        })();
        // SAFETY: The fixture no longer uses its gate, including on failure.
        unsafe {
            CloseHandle(gate);
        }
        result?;
    }
    Ok(())
}
#[cfg(feature = "fault-tests")]
fn incompatible_mapping(report: &Report) -> Result<(), u32> {
    let (mut listener, names) = Endpoint::listen().map_err(|_| 2150_u32)?;
    listener
        .invalidate_version_for_test()
        .map_err(|_| 2151_u32)?;
    let result = Endpoint::open(&names.names(), unsafe { GetCurrentProcessId() });
    if !matches!(
        result,
        Err(v7_hook::transport::Error::Protocol(
            v7_hook::protocol::Error::Corrupt
        ))
    ) {
        return Err(2152);
    }
    report.row("incompatible_mapping", "pass", 0, &[1])
}
#[cfg(feature = "fault-tests")]
fn abandoned_writer(report: &Report) -> Result<(), u32> {
    let (mut listener, names) = Endpoint::listen().map_err(|_| 2110_u32)?;
    let configuration = Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
    write_configuration(&configuration)?;
    Child::execute("C:\\v7\\b8\\h8\\h8_suite.exe --abandon", None)?;
    let mut producer = open_configuration(&configuration)?;
    producer
        .notify_notice(v7_hook::protocol::Notice {
            kind: Kind::Dirty,
            buffer: 0,
            process: 0,
            line_feeds: 0,
        })
        .map_err(|_| 2111_u32)?;
    let record = listener
        .receive(1000)
        .map_err(|_| 2112_u32)?
        .ok_or(2113_u32)?;
    if record.sequence != 1 || record.kind != Kind::Dirty as u32 {
        return Err(2114);
    }
    if producer.recovered_writers() != 1 {
        return Err(2115);
    }
    report.row(
        "abandoned_writer",
        "pass",
        0,
        &[record.sequence, producer.recovered_writers()],
    )
}

#[cfg(feature = "fault-tests")]
fn listener_death(report: &Report) -> Result<(), u32> {
    // SAFETY: Remove only the preceding own fixture's configuration before the new owner writes it.
    unsafe {
        windows_sys::Win32::Storage::FileSystem::DeleteFileW(windows_sys::w!(
            "C:\\v7\\b8\\h8\\configuration.bin"
        ));
    }
    let listener = Child::spawn("C:\\v7\\b8\\h8\\h8_suite.exe --listener", None)?;
    let mut configuration = None;
    for _ in 0..200 {
        if let Ok(value) = read_configuration() {
            configuration = Some(value);
            break;
        }
        unsafe {
            windows_sys::Win32::System::Threading::Sleep(10);
        }
    }
    let configuration = configuration.ok_or(2120_u32)?;
    let mut observer = open_configuration(&configuration)?;
    let writer = Child::spawn(
        "C:\\v7\\b8\\h8\\h8_suite.exe --vt-death",
        Some(&configuration),
    )?;
    let mut full = false;
    for _ in 0..200 {
        if observer.queued_records().map_err(|_| 2121_u32)? == v7_hook::protocol::SLOT_COUNT as u64
        {
            full = true;
            break;
        }
        unsafe {
            windows_sys::Win32::System::Threading::Sleep(10);
        }
    }
    if !full || unsafe { WaitForSingleObject(writer.process.hProcess, 0) } != 258 {
        return Err(2122);
    }
    let started = counter();
    // SAFETY: Terminate only this test's disposable listener, then join the owned native VT writer.
    unsafe {
        windows_sys::Win32::System::Threading::TerminateProcess(listener.process.hProcess, 0);
        if WaitForSingleObject(writer.process.hProcess, 5000) != 0 {
            return Err(2123);
        }
        let mut code = 0;
        GetExitCodeProcess(writer.process.hProcess, &raw mut code);
        if code != 0 {
            report.row("vt_death_exit", "detail", 0, &[u64::from(code)])?;
            return Err(2124);
        }
    }
    report.row(
        "listener_death",
        "pass",
        0,
        &[elapsed(counter() - started)?, 2],
    )
}
#[cfg(feature = "fault-tests")]
fn vt_death_writer() -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Console::{
            GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleMode, WriteConsoleW,
        },
    };
    // SAFETY: The parent supplied a validated console binding and will kill only its separate listener.
    unsafe {
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut original = 0;
        if GetConsoleMode(output, &raw mut original) == 0
            || SetConsoleMode(output, original | 4) == 0
        {
            return Err(2160);
        }
        let source = [u16::from(b'd'); 4];
        for _ in 0..v7_hook::protocol::SLOT_COUNT {
            let mut accepted = 0;
            if WriteConsoleW(output, source.as_ptr(), 4, &raw mut accepted, null()) == 0
                || accepted != 4
            {
                return Err(2161);
            }
        }
        for _ in 0..2 {
            let mut accepted = u32::MAX;
            if WriteConsoleW(output, source.as_ptr(), 4, &raw mut accepted, null()) != 0
                || GetLastError() != 109
                || accepted != 0
            {
                return Err(2162);
            }
        }
        if SetConsoleMode(output, original & !4) == 0 {
            return Err(2163);
        }
        let mut accepted = 0;
        if WriteConsoleW(output, source.as_ptr(), 4, &raw mut accepted, null()) == 0
            || accepted != 4
        {
            return Err(2164);
        }
    }
    Ok(())
}
#[cfg(feature = "fault-tests")]
fn resize_race(report: &Report) -> Result<(), u32> {
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
    let (listener, names) = Endpoint::listen().map_err(|_| 2130_u32)?;
    let configuration = Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
    let context = core::pin::pin!(Consumer::new(listener));
    let context = context.as_ref().get_ref();
    // SAFETY: The consumer is the exclusive queue reader, and is joined below.
    let thread = unsafe {
        CreateThread(
            null(),
            0,
            Some(consume),
            core::ptr::from_ref(context).cast_mut().cast(),
            0,
            null_mut(),
        )
    };
    if thread.is_null() {
        return Err(last_error());
    }
    let result: Result<(), u32> = (|| {
        let child = Child::spawn(
            "C:\\v7\\b8\\h8\\h8-child.exe --resize",
            Some(&configuration),
        )?;
        let mut reads = 0;
        // SAFETY: Every read uses a 80x32 scratch grid; conhost clips the requested rectangle during a concurrent resize.
        unsafe {
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            for _ in 0..100_000 {
                if WaitForSingleObject(child.process.hProcess, 0) == 0 {
                    break;
                }
                read_resizing_console(output)?;
                reads += 1;
                windows_sys::Win32::System::Threading::Sleep(1);
            }
            if reads == 0 || WaitForSingleObject(child.process.hProcess, 0) != 0 {
                return Err(2134);
            }
            let mut code = 0;
            GetExitCodeProcess(child.process.hProcess, &raw mut code);
            if code != 0 {
                return Err(2135);
            }
        }
        report.row("resize_race", "pass", 0, &[reads])
    })();
    context.stop.store(true, Ordering::Release);
    // SAFETY: Join before dropping the pinned queue endpoint.
    unsafe {
        if WaitForSingleObject(thread, 5000) != 0 {
            ExitProcess(98);
        }
        CloseHandle(thread);
    }
    if context.errors.load(Ordering::Acquire) != 0 {
        return Err(2136);
    }
    let records = context.records.load(Ordering::Acquire);
    let feeds = context.feeds.load(Ordering::Acquire);
    // SAFETY: The consumer thread has joined, so this is the sole endpoint access.
    let queued =
        unsafe { (&mut *context.endpoint.get()).queued_records() }.map_err(|_| 2138_u32)?;
    report.row("resize_records", "detail", 0, &[records, feeds, queued])?;
    // Each window and buffer mutation separates the 1001 line-feed notices.
    if records != 3001 || feeds != 1001 || queued != 0 {
        return Err(2137);
    }
    result
}

#[cfg(feature = "fault-tests")]
fn read_resizing_console(output: HANDLE) -> Result<(), u32> {
    use windows_sys::Win32::System::Console::{
        CHAR_INFO, CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo,
        ReadConsoleOutputW, SMALL_RECT,
    };
    // SAFETY: Both grid and rectangle are bounded to 80x32. ReadConsoleOutput clips the rectangle on concurrent shrink.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
        if GetConsoleScreenBufferInfo(output, &raw mut info) == 0 {
            return Err(2131);
        }
        let mut cells: [CHAR_INFO; 80 * 32] = zeroed();
        let mut region = SMALL_RECT {
            Left: 0,
            Top: (info.dwSize.Y - 32).max(0),
            Right: 79.min(info.dwSize.X - 1),
            Bottom: info.dwSize.Y - 1,
        };
        if ReadConsoleOutputW(
            output,
            cells.as_mut_ptr(),
            COORD { X: 80, Y: 32 },
            COORD { X: 0, Y: 0 },
            &raw mut region,
        ) == 0
        {
            return Err(2132);
        }
        if region.Right >= 80 || region.Bottom < region.Top {
            return Err(2133);
        }
    }
    Ok(())
}

#[cfg(feature = "fault-tests")]
fn gate_name(configuration: &Initialization) -> Result<[u16; 128], u32> {
    let mut name = [0; 128];
    let mapping = configuration.names.first().ok_or(2140_u32)?;
    let length = mapping.iter().position(|unit| *unit == 0).ok_or(2141_u32)?;
    name.get_mut(..length)
        .ok_or(2142_u32)?
        .copy_from_slice(mapping.get(..length).ok_or(2143_u32)?);
    for (target, unit) in name.iter_mut().skip(length).zip("-go".encode_utf16()) {
        *target = unit;
    }
    Ok(name)
}
#[cfg(feature = "fault-tests")]
fn vt_writer() -> Result<(), u32> {
    use windows_sys::Win32::System::{
        Console::{GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleMode, WriteConsoleW},
        Threading::{OpenEventW, PROCESS_SYNCHRONIZE},
    };
    let configuration = read_configuration()?;
    let gate_name = gate_name(&configuration)?;
    // SAFETY: The parent created this protected gate. Source and count are fully initialized.
    unsafe {
        let gate = OpenEventW(PROCESS_SYNCHRONIZE, 0, gate_name.as_ptr());
        if gate.is_null() {
            return Err(2144);
        }
        let waited = WaitForSingleObject(gate, 5000);
        CloseHandle(gate);
        if waited != 0 {
            return Err(2145);
        }
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(output, &raw mut mode) == 0 || SetConsoleMode(output, mode | 4) == 0 {
            return Err(2146);
        }
        let letter = if command_contains("--vt-a") {
            u16::from(b'A')
        } else {
            u16::from(b'B')
        };
        let source = [letter; 4097];
        for _ in 0..1000 {
            let mut accepted = 0;
            if WriteConsoleW(output, source.as_ptr(), 4097, &raw mut accepted, null()) == 0
                || accepted != 4097
            {
                return Err(2147);
            }
        }
    }
    Ok(())
}
#[cfg(feature = "fault-tests")]
fn vt_concurrent(report: &Report) -> Result<(), u32> {
    let (listener, names) = Endpoint::listen().map_err(|_| 2150_u32)?;
    let identity = listener.allocate_buffer().ok_or(2151_u32)?;
    let _ = listener.set_active_buffer(identity);
    let mut configuration =
        Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
    configuration.bind_standard_output(identity);
    write_configuration(&configuration)?;
    let name = gate_name(&configuration)?;
    let security = v7_hook::security::UserSecurity::current().map_err(|_| 2152_u32)?;
    // SAFETY: A fresh per-session gate is user-only and never inherited.
    let gate = unsafe {
        windows_sys::Win32::System::Threading::CreateEventW(
            &security.attributes(),
            1,
            0,
            name.as_ptr(),
        )
    };
    if gate.is_null() {
        return Err(last_error());
    }
    let context = core::pin::pin!(Consumer {
        uniform_vt: true,
        ..Consumer::new(listener)
    });
    let context = context.as_ref().get_ref();
    // SAFETY: Exclusive endpoint consumer; the context is pinned until join below.
    let thread = unsafe {
        CreateThread(
            null(),
            0,
            Some(consume),
            core::ptr::from_ref(context).cast_mut().cast(),
            0,
            null_mut(),
        )
    };
    if thread.is_null() {
        unsafe {
            CloseHandle(gate);
        }
        return Err(last_error());
    }
    let result: Result<(), u32> = (|| {
        let first = Child::spawn("C:\\v7\\b8\\h8\\h8_suite.exe --vt-a", Some(&configuration))?;
        let second = Child::spawn("C:\\v7\\b8\\h8\\h8_suite.exe --vt-b", Some(&configuration))?;
        // SAFETY: Release only our two fixture writers, then wait for both owned processes.
        unsafe {
            windows_sys::Win32::System::Threading::SetEvent(gate);
            for child in [&first, &second] {
                if WaitForSingleObject(child.process.hProcess, 10000) != 0 {
                    return Err(2153);
                }
                let mut code = 0;
                GetExitCodeProcess(child.process.hProcess, &raw mut code);
                if code != 0 {
                    report.row("vt_child_exit", "detail", 0, &[u64::from(code)])?;
                    return Err(2154);
                }
            }
        }
        Ok(())
    })();
    context.stop.store(true, Ordering::Release);
    // SAFETY: Join before releasing the pinned consumer context or gate.
    unsafe {
        if WaitForSingleObject(thread, 5000) != 0 {
            ExitProcess(98);
        }
        CloseHandle(thread);
        CloseHandle(gate);
    }
    result?;
    vt_counts(report, context)
}

#[cfg(feature = "fault-tests")]
fn vt_counts(report: &Report, context: &Consumer) -> Result<(), u32> {
    let records = context.records.load(Ordering::Acquire);
    let bytes = context.vt_bytes.load(Ordering::Acquire);
    let errors = context.errors.load(Ordering::Acquire);
    if records != 4000 || bytes != 8_194_000 || errors != 0 {
        return Err(2155);
    }
    report.row(
        "vt_concurrent",
        "pass",
        0,
        &[records, bytes, u64::from(errors)],
    )
}
