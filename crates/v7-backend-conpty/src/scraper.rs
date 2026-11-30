//! Console agent, from the Microsoft Console API contract. Private executable mode.
use crate::windows::Handle;
use alloc::{format, vec, vec::Vec};
use core::{
    fmt::Write as _,
    mem::{size_of, zeroed},
    ptr,
};
use v7_backend_scraper::{Diff, Rect, Shape, Snapshot};
use windows_sys::{
    Win32::{
        Foundation::{
            GetLastError, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
        },
        System::{
            Console::{
                CONSOLE_CURSOR_INFO, CONSOLE_SCREEN_BUFFER_INFO, CONSOLE_SCREEN_BUFFER_INFOEX,
                COORD, GenerateConsoleCtrlEvent, GetConsoleCursorInfo, GetConsoleMode,
                GetConsoleScreenBufferInfo, GetConsoleScreenBufferInfoEx, ReadConsoleOutputW,
                SMALL_RECT, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCtrlHandler,
                SetConsoleScreenBufferSize, SetConsoleWindowInfo, WriteConsoleInputW,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            LibraryLoader::GetModuleFileNameW,
            SystemInformation::GetTickCount64,
            Threading::{
                CREATE_NEW_CONSOLE, CREATE_SUSPENDED, CreateProcessW,
                DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
                InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                PROCESS_INFORMATION, ResumeThread, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES,
                STARTUPINFOEXW, STARTUPINFOW, Sleep, TerminateProcess, UpdateProcThreadAttribute,
                WaitForSingleObject,
            },
        },
    },
    core::w,
};

pub(super) fn send(pipe: HANDLE, kind: u8, bytes: &[u8]) -> Result<(), u32> {
    let utf8 = kind == 0 && core::str::from_utf8(bytes).is_ok();
    let mut remaining = bytes;
    while !remaining.is_empty() {
        let mut end = remaining.len().min(4096);
        if utf8 {
            while end < remaining.len() && remaining.get(end).is_some_and(|b| b & 0xc0 == 0x80) {
                end -= 1;
            }
        }
        let chunk = remaining.get(..end).ok_or(87_u32)?;
        remaining = remaining.get(end..).ok_or(87_u32)?;
        let mut packet = [0; 4101];
        packet[0] = kind;
        packet.get_mut(1..5).ok_or(87_u32)?.copy_from_slice(
            &u32::try_from(chunk.len())
                .map_err(|_| 87_u32)?
                .to_le_bytes(),
        );
        packet
            .get_mut(5..5 + chunk.len())
            .ok_or(87_u32)?
            .copy_from_slice(chunk);
        write(pipe, packet.get(..5 + chunk.len()).ok_or(87_u32)?)?;
    }
    Ok(())
}
fn write(pipe: HANDLE, bytes: &[u8]) -> Result<(), u32> {
    let mut count = 0;
    // SAFETY: Synchronous call with a live slice and writable count.
    if unsafe {
        WriteFile(
            pipe,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).map_err(|_| 87_u32)?,
            &raw mut count,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(unsafe { GetLastError() });
    }
    if count as usize != bytes.len() {
        return Err(29);
    }
    Ok(())
}

pub(super) fn spawn(
    command: &str,
    cols: u16,
    rows: u16,
    input: HANDLE,
    output: HANDLE,
    win7_vt: bool,
) -> Result<(Handle, Handle), u32> {
    let (mut path, exe) = executable_path()?;
    let mut line = agent_command(&exe, command, cols, rows, input, output, win7_vt)?;
    path.push(0);
    // SAFETY: All structures are Win32 POD, handles and buffers live through startup.
    unsafe {
        let job = create_job()?;
        let mut length = 0;
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &raw mut length);
        let mut storage = vec![0_usize; length.div_ceil(size_of::<usize>())];
        let list = storage.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, 1, 0, &raw mut length) == 0 {
            return Err(GetLastError());
        }
        let handles = [input, output];
        let updated = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            handles.as_ptr().cast(),
            size_of_val(&handles),
            ptr::null_mut(),
            ptr::null(),
        );
        SetHandleInformation(input, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        SetHandleInformation(output, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        let mut startup: STARTUPINFOEXW = zeroed();
        startup.StartupInfo.cb = u32::try_from(size_of::<STARTUPINFOEXW>()).map_err(|_| 87_u32)?;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
        startup.StartupInfo.hStdInput = input;
        startup.StartupInfo.hStdOutput = output;
        startup.StartupInfo.hStdError = output;
        startup.lpAttributeList = list;
        let mut process: PROCESS_INFORMATION = zeroed();
        let created =
            updated != 0 && start_agent(&path, &mut line, &startup.StartupInfo, &mut process);
        let error = GetLastError();
        DeleteProcThreadAttributeList(list);
        SetHandleInformation(input, HANDLE_FLAG_INHERIT, 0);
        SetHandleInformation(output, HANDLE_FLAG_INHERIT, 0);
        if !created {
            return Err(error);
        }
        let child = Handle(process.hProcess);
        let thread = Handle(process.hThread);
        if AssignProcessToJobObject(job.0, child.0) == 0 {
            TerminateProcess(child.0, 1);
            return Err(GetLastError());
        }
        if ResumeThread(thread.0) == u32::MAX {
            TerminateProcess(child.0, 1);
            return Err(GetLastError());
        }
        Ok((child, job))
    }
}

/// Run before ordinary CLI dispatch. No window or renderer is initialized here.
#[must_use]
pub fn agent() -> Option<u32> {
    let args = v7_platform_windows::arguments();
    let mode = args.get(1)?;
    let result = if mode == "--v7-console-agent" {
        run(&args)
    } else if mode == v7_defterm::AGENT_SWITCH {
        crate::scraper_defterm::run(&args)
    } else {
        return None;
    };
    // A closed pipe is the app ending the tab; anything else ended the shell's
    // session from here, which the owner otherwise sees only as a closed tab.
    if let Err(error) = result
        && !matches!(error, 109 | 232 | 233)
    {
        v7_platform_windows::trace(format_args!("console agent stopped: error {error}"));
    }
    let path = v7_platform_windows::fonts::environment("V7_SCRAPER_DIAGNOSTIC");
    if !path.is_empty() {
        let _ =
            v7_platform_windows::write_file(&path, format!("{result:?} args={args:?}").as_bytes());
    }
    Some(result.unwrap_or_else(|e| e))
}
fn run(args: &[alloc::string::String]) -> Result<u32, u32> {
    let cols = args.get(2).and_then(|s| s.parse().ok()).ok_or(87_u32)?;
    let rows = args.get(3).and_then(|s| s.parse().ok()).ok_or(87_u32)?;
    // Console allocation can replace standard handles on Win7; use the inherited
    // handle-list values explicitly rather than relying on GetStdHandle afterward.
    let input = args
        .get(4)
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or(87_u32)? as HANDLE;
    let output = args
        .get(5)
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or(87_u32)? as HANDLE;
    allocate()?;
    serve(&Served {
        size: (cols, rows),
        input,
        output,
        command: args.get(6).ok_or(87_u32)?,
        application: None,
        prepare: true,
        vt: args.get(7).map(alloc::string::String::as_str),
    })
}
/// Give this GUI-subsystem process its console.
pub(super) fn allocate() -> Result<(), u32> {
    // SAFETY: A GUI-subsystem executable has no console even with CREATE_NEW_CONSOLE.
    // AllocConsole honors the parent's STARTF_USESHOWWINDOW / SW_HIDE startup settings.
    unsafe {
        if windows_sys::Win32::System::Console::GetConsoleWindow().is_null()
            && windows_sys::Win32::System::Console::AllocConsole() == 0
        {
            return Err(GetLastError());
        }
    }
    Ok(())
}
/// One console session the agent serves: the pipes to Voyager7 and the
/// program to start in the console.
pub(super) struct Served<'a> {
    pub(super) size: (u16, u16),
    pub(super) input: HANDLE,
    pub(super) output: HANDLE,
    pub(super) command: &'a str,
    /// The image to start (`lpApplicationName`), when known exactly.
    pub(super) application: Option<&'a str>,
    /// Add the PowerShell prompt hook to an interactive shell launch.
    pub(super) prepare: bool,
    pub(super) vt: Option<&'a str>,
}
pub(super) fn serve(session: &Served<'_>) -> Result<u32, u32> {
    let (cols, rows) = session.size;
    let (input, output) = (session.input, session.output);
    crate::scraper_hidden::start();
    diagnostic_host();
    let console = console_file(w!("CONOUT$"))?;
    let keyboard = console_file(w!("CONIN$"))?;
    // Before any program writes: a raster face would turn non-OEM text into `?`.
    let _ = crate::scraper_font::keep_unicode(console.0);
    resize(console.0, None, cols, rows, true)?;
    // SAFETY: Retain the pipes privately; descendants receive console handles only.
    unsafe {
        SetHandleInformation(input, HANDLE_FLAG_INHERIT, 0);
        SetHandleInformation(output, HANDLE_FLAG_INHERIT, 0);
        windows_sys::Win32::System::Console::SetStdHandle(STD_INPUT_HANDLE, keyboard.0);
        windows_sys::Win32::System::Console::SetStdHandle(STD_OUTPUT_HANDLE, console.0);
        windows_sys::Win32::System::Console::SetStdHandle(
            windows_sys::Win32::System::Console::STD_ERROR_HANDLE,
            console.0,
        );
    }
    // SAFETY: Ignore broadcast Ctrl+C in the agent; the child resets this handler
    // state. On close the handler waits for the shell (`scraper_close`).
    unsafe {
        SetConsoleCtrlHandler(Some(crate::scraper_close::control), 1);
    }
    let diff = startup_diff(console.0)?;
    crate::scraper_metadata::initialize_title(session.command)?;
    let (child, hook) = start_shell(
        session,
        keyboard.0,
        console.0,
        (diff.startup_attributes(), diff.startup_cursor_size()),
        v7_hook::modes::Output::from_agent(session.vt, crate::windows::is_win7()),
    )?;
    crate::scraper_close::watch(child.0);
    let result = pump(
        input,
        output,
        keyboard.0,
        console.0,
        (&child, hook),
        (cols, rows),
        diff,
    );
    if result.is_err() {
        crate::scraper_close::finish(child.0);
    }
    // The close handler may still be waiting on the shell's handle.
    core::mem::forget(child);
    result
}
fn start_shell(
    session: &Served<'_>,
    keyboard: HANDLE,
    console: HANDLE,
    defaults: (u16, Option<u32>),
    output: v7_hook::modes::Output,
) -> Result<(Handle, Option<crate::scraper_hook::Hook>), u32> {
    let mut line: Vec<u16> = session.command.encode_utf16().chain(Some(0)).collect();
    let mut prepared = [0_u16; 4096];
    if session.prepare
        && let Some(count) =
            v7_hook::shell::prepare(line.get(..line.len() - 1).ok_or(87_u32)?, &mut prepared)
    {
        line = prepared.get(..count).ok_or(87_u32)?.to_vec();
    }
    let application: Option<Vec<u16>> = session
        .application
        .map(|a| a.encode_utf16().chain(Some(0)).collect());
    // SAFETY: Mutable terminated command and initialized startup/process outputs.
    let child = unsafe {
        let mut startup: STARTUPINFOW = zeroed();
        startup.dwFlags = STARTF_USESTDHANDLES;
        startup.hStdInput = keyboard;
        startup.hStdOutput = console;
        startup.hStdError = console;
        startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).map_err(|_| 87_u32)?;
        let mut process: PROCESS_INFORMATION = zeroed();
        if CreateProcessW(
            application.as_ref().map_or(ptr::null(), Vec::as_ptr),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            CREATE_SUSPENDED,
            ptr::null(),
            ptr::null(),
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            return Err(GetLastError());
        }
        let thread = Handle(process.hThread);
        let child = Handle(process.hProcess);
        let hook = crate::scraper_hook::Hook::inject(
            child.0,
            thread.0,
            process.dwProcessId,
            console,
            defaults,
            output,
        );
        if ResumeThread(thread.0) == u32::MAX {
            TerminateProcess(child.0, 1);
            return Err(GetLastError());
        }
        (child, hook)
    };
    Ok(child)
}
fn startup_diff(console: HANDLE) -> Result<Diff, u32> {
    let mut diff = Diff::with_initial_capacity(8 * 1024 * 1024, 256 * 1024).map_err(|_| 8_u32)?;
    // SAFETY: Live console and initialized size-tagged output structure.
    let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = unsafe { zeroed() };
    info.cbSize = u32::try_from(size_of_val(&info)).map_err(|_| 87_u32)?;
    if unsafe { GetConsoleScreenBufferInfoEx(console, &raw mut info) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let mut palette = [[0; 3]; 16];
    for (rgb, color) in palette.iter_mut().zip(info.ColorTable) {
        let [r, g, b, _] = color.to_le_bytes();
        *rgb = [r, g, b];
    }
    diff.set_startup_colors(info.wAttributes, palette);
    // SAFETY: Live console and writable cursor metadata, before launching the shell.
    let mut cursor: CONSOLE_CURSOR_INFO = unsafe { zeroed() };
    if unsafe { GetConsoleCursorInfo(console, &raw mut cursor) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    diff.set_startup_cursor_size(cursor.dwSize);
    Ok(diff)
}
fn console_file(name: *const u16) -> Result<Handle, u32> {
    let security = windows_sys::Win32::Security::SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<windows_sys::Win32::Security::SECURITY_ATTRIBUTES>())
            .map_err(|_| 87_u32)?,
        lpSecurityDescriptor: ptr::null_mut(),
        bInheritHandle: 1,
    };
    // SAFETY: Static terminated console device name; inheritance is set at creation
    // because Win7 console handles do not support SetHandleInformation.
    let handle = unsafe {
        CreateFileW(
            name,
            0xc000_0000,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &raw const security,
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    };
    if handle == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return Err(unsafe { GetLastError() });
    }
    Ok(Handle(handle))
}
/// Buffer height for a window of `height` rows: at least 2048, never shrunk once
/// programs have written to it, and extended at the buffer end.
fn buffer_rows(
    info: &CONSOLE_SCREEN_BUFFER_INFOEX,
    cols: u16,
    height: i16,
    fresh: bool,
) -> Result<i16, u32> {
    let mut buffer_rows = if fresh {
        2048.max(height)
    } else {
        info.dwSize.Y.max(2048).max(height)
    };
    // At the end of its buffer conhost can only enlarge the window upward, over rows
    // the terminal already keeps as history, and they would then exist twice. Give
    // the buffer the missing rows instead: the window grows downward into blanks,
    // exactly as the terminal's own grid does.
    let below = i32::from(info.srWindow.Top.max(0)) + i32::from(height);
    if below > i32::from(buffer_rows)
        && below <= 32_766
        && usize::try_from(below).map_err(|_| 87_u32)? * usize::from(cols)
            <= v7_backend_scraper::CELLS_MAX
    {
        buffer_rows = i16::try_from(below).map_err(|_| 87_u32)?;
    }
    Ok(buffer_rows)
}
/// Give the console a `cols` by `rows` window. `fresh` is the console the agent has
/// just allocated, before any program wrote to it: its buffer is then set to the
/// 2048 rows every supported width fits the snapshot bound with, whatever height
/// the system's defaults gave it (Windows 10 starts with 9001 rows). With `keyboard`,
/// a resize conhost does not announce reaches the console's programs anyway.
fn resize(
    console: HANDLE,
    keyboard: Option<HANDLE>,
    cols: u16,
    rows: u16,
    fresh: bool,
) -> Result<(), u32> {
    if !(2..=512).contains(&cols) || !(2..=200).contains(&rows) {
        return Err(87);
    }
    let width = i16::try_from(cols).map_err(|_| 87_u32)?;
    let height = i16::try_from(rows).map_err(|_| 87_u32)?;
    // SAFETY: Query existing viewport before changing its size.
    let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = unsafe { zeroed() };
    info.cbSize = u32::try_from(size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>()).map_err(|_| 87_u32)?;
    // SAFETY: Console handle and writable structure are live.
    if unsafe { GetConsoleScreenBufferInfoEx(console, &raw mut info) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    if info.dwSize.X == width
        && info.dwSize.Y >= 2048
        && (!fresh || info.dwSize.Y == 2048)
        && info.srWindow.Right - info.srWindow.Left + 1 == width
        && info.srWindow.Bottom - info.srWindow.Top + 1 == height
    {
        return Ok(());
    }
    crate::scraper_fit::window(console, width, height)?;
    let buffer_rows = buffer_rows(&info, cols, height, fresh)?;
    let top = i16::try_from(crate::scraper_acquire::resized_top(
        u16::try_from(info.srWindow.Top.max(0)).map_err(|_| 87_u32)?,
        u16::try_from(info.srWindow.Bottom.max(0)).map_err(|_| 87_u32)?,
        u16::try_from(info.dwCursorPosition.Y.max(0)).map_err(|_| 87_u32)?,
        rows,
        u16::try_from(buffer_rows).map_err(|_| 87_u32)?,
    ))
    .map_err(|_| 87_u32)?;
    // SAFETY: Shrink the window before shrinking the buffer; then grow the window.
    unsafe {
        let small = SMALL_RECT {
            Left: 0,
            Top: top,
            Right: 1,
            Bottom: top + 1,
        };
        if SetConsoleWindowInfo(console, 1, &raw const small) == 0 {
            return Err(GetLastError());
        }
        if SetConsoleScreenBufferSize(
            console,
            COORD {
                X: width,
                Y: buffer_rows,
            },
        ) == 0
        {
            return Err(GetLastError());
        }
        let rect = SMALL_RECT {
            Left: 0,
            Top: top,
            Right: width - 1,
            Bottom: top + height - 1,
        };
        if SetConsoleWindowInfo(console, 1, &raw const rect) == 0 {
            return Err(GetLastError());
        }
    }
    if let Some(keyboard) = keyboard {
        announce_resize(
            keyboard,
            console_size(&info),
            crate::console_input::ConsoleSize {
                buffer: (width, buffer_rows),
                window: (width, height),
            },
        )?;
    }
    Ok(())
}
/// A console's buffer and window sizes from its screen buffer information.
pub(super) fn console_size(
    info: &CONSOLE_SCREEN_BUFFER_INFOEX,
) -> crate::console_input::ConsoleSize {
    let window = info.srWindow;
    crate::console_input::ConsoleSize {
        buffer: (info.dwSize.X, info.dwSize.Y),
        window: (
            window.Right - window.Left + 1,
            window.Bottom - window.Top + 1,
        ),
    }
}
/// Queue the `WINDOW_BUFFER_SIZE_EVENT` conhost leaves out when the agent resized a
/// console without changing its buffer size (`console_input::resize_notice`).
pub(super) fn announce_resize(
    keyboard: HANDLE,
    before: crate::console_input::ConsoleSize,
    after: crate::console_input::ConsoleSize,
) -> Result<(), u32> {
    let mode = || {
        let mut mode = 0;
        // SAFETY: The console input handle is live; the mode is the console's current input mode.
        (unsafe { GetConsoleMode(keyboard, &raw mut mode) } != 0).then_some(mode)
    };
    let Some(size) = crate::console_input::resize_notice(before, after, mode) else {
        return Ok(());
    };
    let input = crate::console_input::buffer_size_record(size).ok_or(87_u32)?;
    // SAFETY: The console input handle is live and the tagged record is initialized.
    unsafe {
        let mut count = 0;
        if WriteConsoleInputW(keyboard, &raw const input, 1, &raw mut count) == 0 || count != 1 {
            return Err(GetLastError());
        }
    }
    Ok(())
}

fn blank_snapshot(cols: u16, rows: u16) -> Result<Snapshot, u32> {
    let mut snapshot = Snapshot::new(cols, 2048).map_err(|_| 87_u32)?;
    snapshot.viewport.bottom = rows.checked_sub(1).ok_or(87_u32)?;
    Ok(snapshot)
}

#[allow(clippy::too_many_lines)] // One bounded agent tick keeps input, ring drain and snapshot ordering explicit.
fn pump(
    input: HANDLE,
    output: HANDLE,
    keyboard: HANDLE,
    console: HANDLE,
    child: (&Handle, Option<crate::scraper_hook::Hook>),
    size: (u16, u16),
    diff: Diff,
) -> Result<u32, u32> {
    let (cols, rows) = size;
    let (child, mut hook) = child;
    let mut old = blank_snapshot(cols, rows)?;
    let mut new = blank_snapshot(cols, rows)?;
    let mut diff = Reconciler::new(diff, cols, rows, keyboard)?;
    let mut metadata = crate::scraper_metadata::Metadata::new(output)?;
    let mut first = true;
    let mut alternate = Alternate::new(cols, rows)?;
    if acquire(
        console,
        output,
        &mut old,
        &mut new,
        &mut diff,
        true,
        hook.as_mut(),
    )? {
        first = false;
    }
    let mut paused = false;
    let mut pause_requested = false;
    let mut snapshot_request = Vec::with_capacity(4096);
    let mut pending_output = false;
    let mut echo = None;
    let mut clock = v7_backend_scraper::clock::Clock::default();
    if v7_hook::perf::ENABLED
        && let Ok(bulk) = v7_platform_windows::fonts::environment("V7_PROFILE_FRAME_MS").parse()
    {
        // Measurement builds only: the frame cadence of sustained output.
        clock.set_bulk_ms(bulk);
    }
    let wake = crate::scraper_wake::Wake::new(input)?;
    // The tab closed at this tick deadline (`scraper_close`).
    let mut closing: Option<u64> = None;
    // Intentional process lifetime loop: one bounded command batch and snapshot per frame.
    loop {
        assert!(old.cells.len() <= v7_backend_scraper::CELLS_MAX);
        if let Some(hook) = &mut hook
            && hook.reclaim
        {
            if alternate.shown() {
                // The primary is repainted from native cells when it is shown again.
                hook.reclaimed();
            } else if reclaim(console, output, &mut old, &mut new, &mut diff, first, hook)? {
                first = false;
            }
        }
        if let Some(hook) = &mut hook {
            // SAFETY: The system clock is always available.
            let now = unsafe { GetTickCount64() };
            if hook.drain(output, &mut diff.terminal, &mut diff.frames, false)? {
                pending_output = true;
                clock.output(now);
            }
            // Replayed text reaches the UI once per frame, like an acquisition.
            if clock.due(now) {
                hook.drain(output, &mut diff.terminal, &mut diff.frames, true)?;
            }
            if hook.take_resync() {
                diff.native_seeded = false;
            }
        }
        if let Some(hook) = &mut hook
            && !alternate.shown()
            && let Some(grid) = hook.columns
            && follow_columns(
                console,
                (&mut old, &mut new),
                &mut diff,
                echo.is_some(),
                hook,
                grid,
            )?
        {
            first = true;
        }
        if let Some(hook) = &mut hook
            && let Some(barrier) = hook.barrier.take()
        {
            if alternate.shown() {
                // The program may have switched back just before this barrier.
                follow_screen(
                    console,
                    output,
                    &mut alternate,
                    &mut diff,
                    Some(hook),
                    &mut first,
                )?;
            }
            let result = if alternate.shown() {
                hidden_barrier(hook, &mut echo, barrier)
            } else if matches!(barrier.kind, 13 | 17) {
                output_mode(
                    console, output, &mut old, &mut new, &mut diff, hook, barrier,
                )
            } else {
                echo_barrier(
                    console, output, &mut old, &mut new, &mut diff, &mut echo, barrier,
                )
            };
            hook.answer_barrier(barrier, result.err().unwrap_or(0))?;
        }
        if let Some(hook) = &mut hook
            && hook.handoff
            && !alternate.shown()
        {
            diff.mirror
                .apply(console, &mut diff.terminal, diff.diff.startup_attributes())?;
            seed_native(console, &mut old, new.viewport.top, &mut diff)?;
            first = false;
            hook.handoff = false;
        }
        if let Some(hook) = &mut hook {
            hook.release_unshown()?;
        }
        if let Some(hook) = &mut hook
            && hook.pending_acquisition()
            && acquire_hook(console, output, &mut old, &mut new, &mut diff, first, hook)?.is_some()
        {
            first = false;
        }
        finish_capture(output, &mut old, &mut new, &mut diff)?;
        let vt_owned = echo.is_some() || hook.as_ref().is_some_and(|h| h.ownership.vt());
        let mut resized = None;
        let mut active = false;
        let mut resume_producers = false;
        for _ in 0..32 {
            if closing.is_some() {
                break;
            }
            let next = match command(input, keyboard, &wake, &mut snapshot_request) {
                // Voyager7 closed the tab: close the console's programs and
                // keep serving it until they have ended.
                Err(error) if crate::scraper_close::tab_closed(error) => {
                    crate::scraper_close::close_window();
                    // SAFETY: The system clock is always available.
                    closing = Some(unsafe { GetTickCount64() } + crate::scraper_close::GRACE_MS);
                    Command::None
                }
                next => next?,
            };
            match next {
                Command::None => break,
                Command::Pause | Command::Snapshot => {
                    pause_requested = true;
                    break;
                }
                Command::Input => {
                    diff.stages.mark(0);
                    active = true;
                    resume_producers = paused;
                    paused = false;
                }
                Command::Resize(c, r) => {
                    if (c, r) != diff.geometry {
                        resized = Some((c, r));
                    }
                    resume_producers = true;
                    paused = false;
                    active = true;
                }
            }
        }
        if pause_requested
            && let Some(acknowledgement) = if alternate.shown() {
                Some(pause_alternate(
                    console,
                    output,
                    &mut diff,
                    hook.as_mut(),
                    &mut alternate,
                )?)
            } else {
                pause(
                    console,
                    output,
                    &mut old,
                    &mut new,
                    &mut diff,
                    (first, echo.is_some(), snapshot_request.is_empty()),
                    hook.as_mut(),
                )?
            }
        {
            first = false;
            if !snapshot_request.is_empty() {
                save_snapshot(console, &snapshot_request)?;
                snapshot_request.clear();
            }
            write(output, &[acknowledgement, 0, 0, 0, 0])?;
            paused = true;
            pause_requested = false;
        }
        // SAFETY: Monotonic clock and live child process handle.
        let now = unsafe { GetTickCount64() };
        if active {
            clock.input(now);
            if (alternate.shown() || !vt_owned || echo.is_some())
                && resized.is_none()
                && !paused
                && input_sample(
                    console,
                    output,
                    &mut old,
                    &mut new,
                    &mut diff,
                    (first, echo.is_some()),
                    hook.as_mut(),
                    &mut alternate,
                )?
            {
                first = false;
                // Input echo is produced by ReadConsole inside conhost, without a
                // completed hook write. Avoid a quantized Windows 7 timer wait.
                clock.sampled(unsafe { GetTickCount64() }, true);
            }
        }
        if !paused && clock.due(now) {
            metadata.refresh(
                output,
                hook.as_ref()
                    .map_or((0, false), crate::scraper_hook::Hook::foreground),
            )?;
            if let Some((c, r)) = resized {
                resize_screens(
                    console,
                    (c, r),
                    (&mut old, &mut new),
                    &mut diff,
                    &mut alternate,
                    echo.is_some(),
                )?;
                first = true;
            }
            let shown = follow_screen(
                console,
                output,
                &mut alternate,
                &mut diff,
                hook.as_mut(),
                &mut first,
            )?;
            let changed = if let Some(changed) = shown {
                changed
            } else if echo.is_some() {
                reconcile_echo(console, output, &mut old, &mut new, &mut diff)?
            } else if vt_owned {
                false
            } else {
                acquire(
                    console,
                    output,
                    &mut old,
                    &mut new,
                    &mut diff,
                    first,
                    hook.as_mut(),
                )?
            };
            if changed
                || !hook
                    .as_ref()
                    .is_some_and(crate::scraper_hook::Hook::pending_acquisition)
            {
                first = false;
            }
            let streamed = diff.frames.take_streamed_rows();
            let rows = u32::from(diff.geometry.1);
            clock.sampled_output(
                now,
                changed || active || streamed != 0,
                !active && (diff.acquired_rows >= rows || streamed >= rows),
            );
            pending_output = false;
        } else if resized.is_some() {
            // Resize commands are rare reconfiguration; do not drop them during coalescing.
            let (c, r) = resized.ok_or(87_u32)?;
            resize_screens(
                console,
                (c, r),
                (&mut old, &mut new),
                &mut diff,
                &mut alternate,
                echo.is_some(),
            )?;
            first = true;
        }
        if resume_producers && let Some(hook) = &mut hook {
            // Without a capture here (the console moved, or the lock was busy) the
            // requested acquisition stays pending and repaints on a later tick.
            if resized.is_some()
                && !vt_owned
                && !alternate.shown()
                && acquire_hook(console, output, &mut old, &mut new, &mut diff, first, hook)?
                    .is_some()
            {
                first = false;
                finish_capture(output, &mut old, &mut new, &mut diff)?;
            }
            hook.pause(false)?;
        }
        if let Some(hook) = &mut hook {
            hook.arm_notifications(!pending_output)?;
        }
        // SAFETY: Nonblocking process status check and bounded sleep.
        unsafe {
            if WaitForSingleObject(child.0, 0) == WAIT_OBJECT_0 {
                if let Some(hook) = &mut hook {
                    hook.drain(output, &mut diff.terminal, &mut diff.frames, true)?;
                }
                if !vt_owned && !alternate.shown() {
                    acquire(
                        console,
                        output,
                        &mut old,
                        &mut new,
                        &mut diff,
                        first,
                        hook.as_mut(),
                    )?;
                }
                let mut code = 0;
                GetExitCodeProcess(child.0, &raw mut code);
                return Ok(code);
            }
            let mut wait = if paused {
                256
            } else {
                clock.wait_ms(GetTickCount64())
            };
            if let Some(deadline) = closing {
                let now = GetTickCount64();
                if now >= deadline {
                    // The shell outlived the grace period; Voyager7 ends it.
                    return Err(109);
                }
                wait = crate::scraper_close::closing_wait_ms(now, deadline, wait);
            }
            wake.wait(hook.as_ref().map(crate::scraper_hook::Hook::event), wait);
            diff.stages.mark(1);
        }
    }
}
/// A screen buffer some program activated, shown on the terminal's alternate
/// screen while it stays active. Its cells are read without a ledger.
struct Alternate {
    screens: v7_backend_scraper::screen::Screens,
    old: Snapshot,
    new: Snapshot,
    first: bool,
    /// Last time the active buffer was checked while the primary was shown.
    checked: u64,
}
impl Alternate {
    fn new(cols: u16, rows: u16) -> Result<Self, u32> {
        Ok(Self {
            screens: v7_backend_scraper::screen::Screens::default(),
            old: blank_snapshot(cols, rows)?,
            new: blank_snapshot(cols, rows)?,
            first: true,
            checked: 0,
        })
    }
    fn shown(&self) -> bool {
        self.screens.alternate()
    }
    fn reset(&mut self, cols: u16, rows: u16) -> Result<(), u32> {
        self.old = blank_snapshot(cols, rows)?;
        self.new = blank_snapshot(cols, rows)?;
        self.first = true;
        Ok(())
    }
}
/// How often the primary's tick looks for an activated buffer. A switch costs
/// at most this long to appear; each look is a handful of console calls.
const SCREEN_CHECK_MS: u64 = 32;
/// Follow the console's active screen buffer onto the terminal's screens.
/// Some(changed) while an activated buffer is shown (and was repainted this
/// tick); None while the primary is shown and the caller scrapes it as usual.
fn follow_screen(
    console: HANDLE,
    output: HANDLE,
    alternate: &mut Alternate,
    diff: &mut Reconciler,
    hook: Option<&mut crate::scraper_hook::Hook>,
    first: &mut bool,
) -> Result<Option<bool>, u32> {
    use v7_backend_scraper::screen::{ENTER, LEAVE, Step};
    // SAFETY: The system clock is always available.
    let now = unsafe { GetTickCount64() };
    if !alternate.shown() && now.saturating_sub(alternate.checked) < SCREEN_CHECK_MS {
        return Ok(None);
    }
    alternate.checked = now;
    let (observed, active) = crate::scraper_screen::observe(console)?;
    let step = alternate.screens.observe(observed);
    if !matches!(step, Step::Primary | Step::Alternate) {
        trace_note(
            &diff.trace,
            format_args!("screen {step:?} observed={observed:?}"),
        )?;
    }
    match step {
        Step::Primary => Ok(None),
        Step::Enter => {
            diff.frames.end_stream();
            diff.terminal.write(ENTER);
            send(output, 0, ENTER)?;
            let (cols, rows) = diff.geometry;
            alternate.reset(cols, rows)?;
            if let Some(hook) = hook {
                hook.alternate = true;
            }
            let active = active.ok_or(87_u32)?;
            render_alternate(active.0, output, alternate, diff).map(Some)
        }
        Step::Alternate => match active {
            Some(active) => render_alternate(active.0, output, alternate, diff).map(Some),
            None => Ok(Some(false)),
        },
        Step::Leave => {
            diff.terminal.write(LEAVE);
            send(output, 0, LEAVE)?;
            if let Some(hook) = hook {
                hook.alternate = false;
            }
            // The primary was not resized while it was hidden.
            resize(
                console,
                Some(diff.keyboard),
                diff.geometry.0,
                diff.geometry.1,
                false,
            )?;
            diff.native_seeded = false;
            *first = true;
            Ok(None)
        }
    }
}
fn render_alternate(
    active: HANDLE,
    output: HANDLE,
    alternate: &mut Alternate,
    diff: &mut Reconciler,
) -> Result<bool, u32> {
    let (cols, rows) = diff.geometry;
    // A buffer that refuses the terminal's size is drawn once it accepts it;
    // read at another size it would resize the agent's model.
    if crate::scraper_screen::fit(active, diff.keyboard, cols, rows).is_err() {
        return Ok(false);
    }
    let first = alternate.first;
    let changed = reconcile(
        active,
        output,
        &mut alternate.old,
        &mut alternate.new,
        diff,
        first,
    )?;
    alternate.first = false;
    Ok(changed)
}
/// While an activated buffer is shown, the primary is neither read nor drawn:
/// barriers only update ownership, and the primary is repainted when it returns.
fn hidden_barrier(
    hook: &mut crate::scraper_hook::Hook,
    echo: &mut Option<(u32, u64)>,
    barrier: crate::scraper_hook::Barrier,
) -> Result<(), u32> {
    match barrier.kind {
        6 => *echo = Some((barrier.process, barrier.buffer)),
        7 => *echo = None,
        _ => {
            if barrier.lend {
                hook.lend(barrier.buffer, barrier.child);
            } else if barrier.value & 4 != 0 {
                if hook.lent_to_live_child(barrier.buffer) {
                    return Ok(());
                }
                hook.end_cell_lend(barrier.buffer);
            }
            return hook.applied_mode(barrier);
        }
    }
    Ok(())
}
/// A terminal resize. A hidden primary keeps its size until it is shown again;
/// an activated buffer is fitted when it is next read.
fn resize_screens(
    console: HANDLE,
    size: (u16, u16),
    snapshots: (&mut Snapshot, &mut Snapshot),
    diff: &mut Reconciler,
    alternate: &mut Alternate,
    echoing: bool,
) -> Result<(), u32> {
    let (cols, rows) = size;
    let (old, new) = snapshots;
    if !alternate.shown() {
        resize(console, Some(diff.keyboard), cols, rows, false)?;
    }
    diff.resize(cols, rows)?;
    *old = blank_snapshot(cols, rows)?;
    *new = blank_snapshot(cols, rows)?;
    alternate.reset(cols, rows)?;
    if alternate.shown() {
        Ok(())
    } else {
        rebase_echo(console, old, echoing)
    }
}
/// The unhooked child a VT owner lent the screen to has exited, or VT text ended a
/// cell lend. Capture the final native screen (an MSYS pager restores the saved
/// one) before applying any record its parent wrote afterwards. False while a
/// producer holds the call lock for anything but a reply from this agent.
fn reclaim(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    first: bool,
    hook: &mut crate::scraper_hook::Hook,
) -> Result<bool, u32> {
    // SAFETY: The token is released below on every path while the hook stays live.
    let token = unsafe { hook.hold() }?;
    // The draining stopped for this capture, so a producer that took the call lock
    // for a round trip (PowerShell asks for the cursor right after the text that
    // ended a progress pane's cell lend) waits for an answer queued behind it.
    // Waiting for its lock would time its call out: capture under its lock instead.
    if token.is_none() && !hook.producer_waiting()? {
        return Ok(false);
    }
    let vt = hook.ownership.vt();
    let result = if vt {
        Ok(false)
    } else {
        // SAFETY: The call lock is held throughout, by the token above or by a
        // producer blocked on a reply this agent sends only after the capture.
        unsafe {
            hook.capture_held(|ledger| capture_native(console, old, new, diff, ledger, first))
        }
    };
    // SAFETY: This is the unique token taken above, if any.
    let released = token.map_or(Ok(()), |token| unsafe { hook.release(token) });
    // The console moved during the read: reclaim on a later tick.
    let captured = crate::scraper_settle::settled(result)?;
    released?;
    if captured.is_none() {
        return Ok(false);
    }
    finish_capture(output, old, new, diff)?;
    hook.reclaimed();
    Ok(!vt)
}
/// DECCOLM or RIS changed the agent's model width: resize the hidden console
/// as the host resize barrier does, under the call lock so no producer touches
/// the console meanwhile. A producer holding the lock defers this to a later
/// tick; draining continues so that producer can finish. True when resized.
fn follow_columns(
    console: HANDLE,
    snapshots: (&mut Snapshot, &mut Snapshot),
    diff: &mut Reconciler,
    echoing: bool,
    hook: &mut crate::scraper_hook::Hook,
    grid: (u16, u16),
) -> Result<bool, u32> {
    let Some((cols, rows)) = v7_core::column_resize::agent_console(grid, diff.geometry) else {
        hook.columns = None;
        return Ok(false);
    };
    // SAFETY: The token is released below on every path while the hook stays live.
    let Some(token) = (unsafe { hook.hold() })? else {
        return Ok(false);
    };
    let (old, new) = snapshots;
    let result = (|| {
        resize(console, Some(diff.keyboard), cols, rows, false)?;
        diff.resize(cols, rows)?;
        *old = blank_snapshot(cols, rows)?;
        *new = blank_snapshot(cols, rows)?;
        rebase_echo(console, old, echoing)
    })();
    // SAFETY: This is the unique token taken above.
    let released = unsafe { hook.release(token) };
    result?;
    released?;
    hook.columns = None;
    Ok(true)
}
pub(super) const NATIVE_PAUSED: u8 = 1;
pub(super) const VT_PAUSED: u8 = 2;

fn pause(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    state: (bool, bool, bool),
    hook: Option<&mut crate::scraper_hook::Hook>,
) -> Result<Option<u8>, u32> {
    let (first, echoing, resize) = state;
    let Some(hook) = hook.filter(|hook| hook.credit()) else {
        reconcile(console, output, old, new, diff, first)?;
        return Ok(Some(NATIVE_PAUSED));
    };
    hook.pause(true)?;
    // SAFETY: The hook stays live and every path below releases this token before returning.
    let Some(token) = (unsafe { hook.hold()? }) else {
        return Ok(None);
    };
    let result: Result<Option<u8>, u32> = (|| {
        hook.drain(output, &mut diff.terminal, &mut diff.frames, true)?;
        if hook.barrier.is_some() || hook.reclaim {
            return Ok(None);
        }
        if hook.take_resync() {
            diff.native_seeded = false;
        }
        if hook.handoff {
            diff.mirror
                .apply(console, &mut diff.terminal, diff.diff.startup_attributes())?;
            seed_native(console, old, new.viewport.top, diff)?;
            hook.handoff = false;
        }
        // Cooked input echo overlays an existing VT viewport even if the
        // last writer has already left the hook's live owner list.
        let capture = if echoing || hook.ownership.vt() {
            None
        } else {
            // SAFETY: The token acquired above protects the native capture and ledger throughout this callback.
            Some(unsafe {
                hook.capture_held(|ledger| capture_native(console, old, new, diff, ledger, first))
            })
        };
        let paused = crate::scraper_settle::paused(capture)?;
        if paused.reseed {
            diff.native_seeded = false;
        }
        Ok(Some(if paused.vt { VT_PAUSED } else { NATIVE_PAUSED }))
    })();
    // SAFETY: This is the unique unreleased token from hold(), including the error paths in result.
    unsafe {
        hook.release(token)?;
    }
    let ready = result?;
    finish_capture(output, old, new, diff)?;
    if let Some(acknowledgement) = ready {
        let reflow = acknowledgement == VT_PAUSED;
        if reflow && resize {
            // The UI reflows right after this acknowledgement; padding is not text.
            hook.erase_trailing_blanks(output, &mut diff.terminal)?;
        }
        diff.terminal.set_resize_reflow(reflow);
        // Match the UI terminal's cursor during VT-owned expansion.
        diff.terminal
            .set_resize_pull_scrollback(!reflow)
            .map_err(|_| 87_u32)?;
    }
    Ok(ready)
}
/// Stop producers and show the activated buffer as it is before the UI resizes.
/// Its screen does not reflow; the program redraws at the new size.
fn pause_alternate(
    console: HANDLE,
    output: HANDLE,
    diff: &mut Reconciler,
    hook: Option<&mut crate::scraper_hook::Hook>,
    alternate: &mut Alternate,
) -> Result<u8, u32> {
    if let Some(hook) = hook.filter(|hook| hook.credit()) {
        hook.pause(true)?;
        hook.drain(output, &mut diff.terminal, &mut diff.frames, true)?;
    }
    if let (_, Some(active)) = crate::scraper_screen::observe(console)? {
        render_alternate(active.0, output, alternate, diff)?;
    }
    diff.terminal.set_resize_reflow(false);
    diff.terminal
        .set_resize_pull_scrollback(true)
        .map_err(|_| 87_u32)?;
    Ok(NATIVE_PAUSED)
}
#[allow(clippy::too_many_arguments)] // The primary's and the activated buffer's state stay explicit.
fn input_sample(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    modes: (bool, bool),
    mut hook: Option<&mut crate::scraper_hook::Hook>,
    alternate: &mut Alternate,
) -> Result<bool, u32> {
    let (first, overlay) = modes;
    let started = v7_platform_windows::fonts::ticks();
    // One handle for the whole sample, closed before the agent waits again.
    let active = if alternate.shown() {
        match crate::scraper_screen::observe(console)? {
            (_, Some(active)) => Some(active),
            // Switched back: the next tick shows the primary again.
            _ => return Ok(false),
        }
    } else {
        None
    };
    // Bounded only to active input. Idle still blocks on the existing events.
    for _ in 0..2048 {
        let changed = if let Some(active) = &active {
            render_alternate(active.0, output, alternate, diff)?
        } else if overlay {
            reconcile_echo(console, output, old, new, diff)?
        } else {
            acquire(console, output, old, new, diff, first, hook.as_deref_mut())?
        };
        if changed {
            return Ok(true);
        }
        if v7_platform_windows::fonts::elapsed_us(started) >= 8000 {
            break;
        }
        // SAFETY: Yield to the shell/conhost threads rather than raising timer resolution.
        unsafe {
            Sleep(0);
        }
    }
    Ok(false)
}
fn output_mode(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    hook: &mut crate::scraper_hook::Hook,
    mut barrier: crate::scraper_hook::Barrier,
) -> Result<(), u32> {
    if barrier.kind == 17 {
        // SAFETY: The agent owns a readable console handle even when the writer only has write access.
        unsafe {
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
            let mut mode = 0;
            if GetConsoleScreenBufferInfo(console, &raw mut info) == 0
                || GetConsoleMode(console, &raw mut mode) == 0
            {
                return Err(GetLastError());
            }
            barrier.value = u64::from(mode | 4) | (u64::from(info.wAttributes) << 32);
        }
    }
    if barrier.value & 4 == 0 {
        // Only VT text the hidden console lacks needs mirroring. A buffer that is
        // native already (a second unhooked child lent the screen) keeps its
        // frames, or native changes not yet emitted would be lost.
        if hook.ownership.vt() || hook.handoff {
            diff.mirror
                .apply(console, &mut diff.terminal, diff.diff.startup_attributes())?;
            read_steady(console, old, new.viewport.top)?;
            diff.frames.seed(old)?;
            diff.native_seeded = true;
        }
        if barrier.lend {
            hook.lend(barrier.buffer, barrier.child);
        }
    } else {
        if hook.lent_to_live_child(barrier.buffer) {
            // The owner re-asserts VT (nu does right after spawning) while the
            // unhooked child it started still draws native cells: stay native.
            return Ok(());
        }
        hook.end_cell_lend(barrier.buffer);
        if !hook.ownership.vt() {
            reconcile(console, output, old, new, diff, false)?;
            diff.rendition.clear();
            write!(
                diff.rendition,
                "{}",
                v7_backend_scraper::attributes::Attributes {
                    value: u16::try_from((barrier.value >> 32) & 0xffff).map_err(|_| 87_u32)?,
                    defaults: diff.diff.startup_attributes(),
                }
            )
            .map_err(|_| 8_u32)?;
            diff.terminal.write(diff.rendition.as_bytes());
            send(output, 0, diff.rendition.as_bytes())?;
        }
        let wrap: &[u8] = if barrier.value & 2 != 0 {
            b"\x1b[?7h"
        } else {
            b"\x1b[?7l"
        };
        diff.terminal.write(wrap);
        send(output, 0, wrap)?;
        let newline: &[u8] = if barrier.value & 8 == 0 {
            b"\x1b[20h"
        } else {
            b"\x1b[20l"
        };
        diff.terminal.write(newline);
        send(output, 0, newline)?;
    }
    hook.applied_mode(barrier)
}
fn echo_barrier(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    echo: &mut Option<(u32, u64)>,
    barrier: crate::scraper_hook::Barrier,
) -> Result<(), u32> {
    let owner = (barrier.process, barrier.buffer);
    if barrier.kind == 6 {
        if echo.is_some() {
            return Err(170);
        }
        read_steady(console, new, old.viewport.top)?;
        core::mem::swap(old, new);
        *echo = Some(owner);
    } else {
        if *echo != Some(owner) {
            return Err(87);
        }
        reconcile_echo(console, output, old, new, diff)?;
        *echo = None;
    }
    Ok(())
}
/// A resize inside an echo epoch must not compare the next native read against a
/// blank screen: every cell conhost echoed earlier would be overlaid again, on top
/// of text the terminal received as VT. Only echo after this point is new.
fn rebase_echo(console: HANDLE, old: &mut Snapshot, echoing: bool) -> Result<(), u32> {
    if echoing {
        read_steady(console, old, 0)?;
    }
    Ok(())
}
/// Seed the native frame once VT hands the console back. If a program the hook
/// does not reach moves the console meanwhile, the next acquisition repaints.
fn seed_native(
    console: HANDLE,
    old: &mut Snapshot,
    previous_top: u16,
    diff: &mut Reconciler,
) -> Result<(), u32> {
    diff.native_seeded =
        crate::scraper_settle::settled(read_steady(console, old, previous_top))?.is_some();
    if diff.native_seeded {
        diff.frames.seed(old)?;
    }
    Ok(())
}
fn read_steady(console: HANDLE, snapshot: &mut Snapshot, previous_top: u16) -> Result<(), u32> {
    for _ in 0..4 {
        match read(console, snapshot, previous_top) {
            Err(crate::scraper_settle::MOVED) => {}
            result => return result,
        }
    }
    Err(crate::scraper_settle::MOVED)
}
fn reconcile_echo(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
) -> Result<bool, u32> {
    diff.stages.mark(2);
    if crate::scraper_settle::settled(read_steady(console, new, old.viewport.top))?.is_none() {
        return Ok(false);
    }
    diff.stages.mark(3);
    let geometry = (new.viewport.columns(), new.viewport.rows());
    if geometry != (old.viewport.columns(), old.viewport.rows()) {
        diff.resize(geometry.0, geometry.1)?;
        core::mem::swap(old, new);
        return Ok(true);
    }
    let changed = new.viewport != old.viewport
        || new.cursor != old.cursor
        || new.palette != old.palette
        || (0..new.viewport.rows()).any(|row| new.row(row) != old.row(row));
    if !changed {
        return Ok(false);
    }
    let scroll = i32::from(old.viewport.top) - i32::from(new.viewport.top);
    diff.rendition.clear();
    write!(
        diff.rendition,
        "{}",
        diff.terminal.rendition().map_err(|_| 87_u32)?
    )
    .map_err(|_| 8_u32)?;
    assert!(diff.rendition.len() <= 256);
    let bytes = diff
        .diff
        .emit_overlay(old, new, scroll)
        .map_err(|_| 87_u32)?;
    diff.terminal.write(bytes);
    diff.stages.mark(4);
    send(output, 0, bytes)?;
    diff.stages.emitted();
    diff.terminal.write(diff.rendition.as_bytes());
    send(output, 0, diff.rendition.as_bytes())?;
    core::mem::swap(old, new);
    Ok(true)
}
struct NativeCapture {
    departed: crate::scraper_acquire::Departed,
    first: bool,
}
struct Reconciler {
    diff: Diff,
    /// The console's input buffer, for the notices the agent queues to its programs.
    keyboard: HANDLE,
    model: Diff,
    trace: alloc::string::String,
    terminal: v7_vt::Terminal,
    geometry: (u16, u16),
    native_seeded: bool,
    pending_capture: Option<NativeCapture>,
    /// Pen of the stream opened by the latest capture, if the hook may publish text.
    stream: Option<u16>,
    /// Last buffer row known blank below the viewport, with the pen it was verified against.
    fresh: Option<(u16, u16)>,
    acquired_rows: u32,
    stages: crate::scraper_trace::Stages,
    frames: crate::scraper_acquire::Frames,
    rendition: alloc::string::String,
    mirror: crate::scraper_mirror::Mirror,
    /// Instrumented builds only: 1 skips the native read, 2 reads but publishes nothing.
    skip: u8,
}
impl Reconciler {
    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), u32> {
        if self.geometry != (cols, rows) {
            self.terminal.resize(cols, rows).map_err(|_| 87_u32)?;
            self.geometry = (cols, rows);
            self.frames.resize(cols, rows)?;
            self.native_seeded = false;
            self.acquired_rows = 0;
            self.stream = None;
            self.fresh = None;
        }
        Ok(())
    }
    fn new(diff: Diff, cols: u16, rows: u16, keyboard: HANDLE) -> Result<Self, u32> {
        let mut terminal = v7_vt::Terminal::new(cols, rows).map_err(|_| 8_u32)?;
        terminal.set_resize_reflow(false);
        // Hooked VT output can switch DECCOLM; the hidden console follows it.
        terminal
            .enable_column_resize_requests(false)
            .map_err(|_| 87_u32)?;
        Ok(Self {
            keyboard,
            model: diff.fork().map_err(|_| 8_u32)?,
            terminal,
            geometry: (cols, rows),
            native_seeded: false,
            pending_capture: None,
            stream: None,
            fresh: None,
            acquired_rows: 0,
            stages: crate::scraper_trace::Stages::new(),
            frames: crate::scraper_acquire::Frames::new(cols, rows)?,
            rendition: alloc::string::String::with_capacity(256),
            mirror: crate::scraper_mirror::Mirror::new()?,
            skip: if v7_hook::perf::ENABLED {
                v7_platform_windows::fonts::environment("V7_PROFILE_SKIP")
                    .parse()
                    .unwrap_or(0)
            } else {
                0
            },
            diff,
            trace: v7_platform_windows::fonts::environment("V7_SCRAPER_TRACE"),
        })
    }
}
fn acquire(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    first: bool,
    hook: Option<&mut crate::scraper_hook::Hook>,
) -> Result<bool, u32> {
    if let Some(hook) = hook
        && hook.credit()
    {
        let changed = acquire_hook(console, output, old, new, diff, first, hook)?.unwrap_or(false);
        finish_capture(output, old, new, diff)?;
        return Ok(changed);
    }
    reconcile(console, output, old, new, diff, first)
}
/// One native acquisition: nothing a producer published before it may remain unreplayed.
fn acquire_hook(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    first: bool,
    hook: &mut crate::scraper_hook::Hook,
) -> Result<Option<bool>, u32> {
    let Some(held) = hook.hold_drained(output, &mut diff.terminal, &mut diff.frames)? else {
        return Ok(None);
    };
    if hook.take_resync() {
        diff.native_seeded = false;
    }
    let captured = hook.capture(held, |ledger| {
        capture_native(console, old, new, diff, ledger, first)
    });
    // Text replayed under the lock precedes the frame this capture will emit.
    hook.forward(output)?;
    captured
}
#[allow(clippy::too_many_lines)] // One capture transaction: read, verify, project, renew credit.
fn capture_native(
    console: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    ledger: &mut v7_hook::legacy::Ledger,
    first: bool,
) -> Result<bool, u32> {
    diff.stages.mark(2);
    let first = first || !diff.native_seeded;
    let layout = ledger.layout();
    if diff.skip == 1
        && !first
        && let Some(layout) = layout
    {
        let ((columns, rows), (column, row)) = (layout.geometry(), layout.cursor());
        let mode = ledger.mode();
        let _ = ledger.reset(columns, rows, column, row, mode);
        return Ok(false);
    }
    // A streamed epoch was already replayed row by row: only the viewport is read.
    let streamed = ledger.streamed();
    diff.acquired_rows = if streamed {
        0
    } else {
        layout.map_or(0, v7_hook::legacy::Layout::advanced_rows)
    };
    let retained = if streamed {
        u16::MAX
    } else {
        layout
            .filter(|layout| layout.advanced_rows() != 0)
            .map_or(unpredicted_top(old), |layout| {
                old.viewport
                    .top
                    .saturating_sub(u16::try_from(layout.scrolled()).unwrap_or(u16::MAX))
            })
    };
    read_steady(console, new, retained)?;
    diff.stages.mark(3);
    if !first && (new.viewport.columns(), new.viewport.rows()) != diff.geometry {
        fit_viewport(console, old)?;
        read_steady(console, new, retained)?;
    }
    let mut mode = 0;
    // SAFETY: Borrowed native console output and initialized mode storage.
    if unsafe { windows_sys::Win32::System::Console::GetConsoleMode(console, &raw mut mode) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let advanced = layout.is_some_and(|layout| layout.advanced_rows() != 0);
    if advanced && ledger.mode() != mode {
        return Err(13);
    }
    if layout.is_none() || (old.columns, old.rows) != (new.columns, new.rows) {
        diff.fresh = None;
    }
    diff.resize(new.viewport.columns(), new.viewport.rows())?;
    let changed = first
        || advanced
        || streamed
        || old.columns != new.columns
        || old.rows != new.rows
        || old.viewport != new.viewport
        || old.cursor != new.cursor
        || old.palette != new.palette
        || (0..new.viewport.rows()).any(|row| new.row(row) != old.row(row));
    assert!(diff.pending_capture.is_none());
    if changed {
        diff.pending_capture = Some(NativeCapture {
            departed: match layout {
                _ if streamed => crate::scraper_acquire::Departed::Replayed,
                Some(layout) => crate::scraper_acquire::Departed::Predicted(layout),
                None => crate::scraper_acquire::Departed::Retained,
            },
            first,
        });
    }
    let reset = ledger.reset(
        new.columns,
        new.rows,
        new.cursor.column,
        new.cursor.row,
        mode,
    );
    diff.stream = None;
    if reset
        && diff.skip == 0
        && let Some(limit) = stream_limit(console, new, diff, mode)?
    {
        ledger.allow_stream(limit);
        diff.stream = Some(new.attributes);
    }
    if !changed {
        // The frame already equals this capture; a changed one is opened once emitted.
        open_stream(diff);
    }
    Ok(changed)
}
fn open_stream(diff: &mut Reconciler) {
    match diff.stream {
        Some(attributes) => diff
            .frames
            .begin_stream(attributes, diff.diff.startup_attributes()),
        None => diff.frames.end_stream(),
    }
}
/// Rows examined below the viewport per acquisition before text may scroll them into view.
const FRESH_ROWS: u16 = 256;
/// The last buffer row the hook may advance to while publishing text instead of
/// stopping for a read-back, or None when this console state cannot be replayed.
/// Replay assumes each row scrolled into the viewport arrives blank in the current
/// pen. That is how conhost creates rows at the end of its buffer; rows that
/// already exist below the viewport are read here once and then remembered.
fn stream_limit(
    console: HANDLE,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    mode: u32,
) -> Result<Option<u16>, u32> {
    let viewport = new.viewport;
    // Reverse video and underline also style the blank cells of a scrolled-in row.
    if mode & 0x000f != 3
        || new.attributes & 0xff00 != 0
        || viewport.left != 0
        || viewport.right + 1 != new.columns
        || new.cursor.row < viewport.top
        || new.cursor.row > viewport.bottom
        || (viewport.columns(), viewport.rows()) != diff.geometry
    {
        diff.fresh = None;
        return Ok(None);
    }
    let last = new.rows - 1;
    if viewport.bottom == last {
        return Ok(Some(last));
    }
    let mut through = match diff.fresh {
        Some((through, attributes))
            if attributes == new.attributes && through >= viewport.bottom =>
        {
            through
        }
        _ => viewport.bottom,
    };
    if through < last && through - viewport.bottom < FRESH_ROWS / 2 {
        let bottom = last.min(through + FRESH_ROWS);
        read_rows(console, new, through + 1, bottom)?;
        let width = usize::from(new.columns);
        for row in through + 1..=bottom {
            let start = usize::from(row) * width;
            let blank = new.cells.get(start..start + width).is_some_and(|cells| {
                cells
                    .iter()
                    .all(|cell| cell.character == 32 && cell.attributes == new.attributes)
            });
            if !blank {
                break;
            }
            through = row;
        }
    }
    diff.fresh = Some((through, new.attributes));
    Ok(Some(through))
}
// Snapshot ownership is local now. Release the native writer lock before VT
// conversion or pipe backpressure; the next credit epoch cannot overwrite it.
fn finish_capture(
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
) -> Result<(), u32> {
    let Some(NativeCapture { departed, first }) = diff.pending_capture.take() else {
        return Ok(());
    };
    trace_frame(&diff.trace, new, first, first)?;
    let bytes = diff.frames.emit(&mut diff.diff, old, new, departed, first).inspect_err(|error| {
        if !diff.trace.is_empty() {
            let _ = v7_platform_windows::write_file(&format!("{}.prediction", diff.trace), format!("error={error} first={first} departed={departed:?} old={:?}/{:?} new={:?}/{:?}\r\n", old.viewport, old.cursor, new.viewport, new.cursor).as_bytes());
        }
    })?;
    diff.stages.mark(4);
    if diff.skip != 2 || first {
        send(output, 0, bytes)?;
    }
    diff.terminal
        .write(diff.frames.emit_model(&mut diff.model, first)?);
    diff.stages.emitted();
    diff.native_seeded = true;
    open_stream(diff);
    core::mem::swap(old, new);
    Ok(())
}

fn reconcile(
    console: HANDLE,
    output: HANDLE,
    old: &mut Snapshot,
    new: &mut Snapshot,
    diff: &mut Reconciler,
    first: bool,
) -> Result<bool, u32> {
    let first = first || !diff.native_seeded;
    if !first {
        fit_viewport(console, old)?;
    }
    match read(console, new, unpredicted_top(old)) {
        Ok(()) => {}
        Err(1237) => return Ok(true),
        Err(error) => return Err(error),
    }
    diff.resize(new.viewport.columns(), new.viewport.rows())?;
    let changed = first
        || new.columns != old.columns
        || new.rows != old.rows
        || new.viewport != old.viewport
        || new.cursor != old.cursor
        || new.palette != old.palette
        || (0..new.viewport.rows()).any(|y| new.row(y) != old.row(y));
    // Window coordinates are not a count of line feeds. A clear or cursor move
    // can relocate the window in either direction without scrolling the buffer.
    let repaint = first
        || old.viewport.columns() != new.viewport.columns()
        || old.viewport.rows() != new.viewport.rows();
    trace_frame(&diff.trace, new, first, repaint)?;
    if !changed {
        return Ok(false);
    }
    let bytes = diff.frames.emit(
        &mut diff.diff,
        old,
        new,
        crate::scraper_acquire::Departed::Retained,
        repaint,
    )?;
    let mut header = [0; 5];
    header.get_mut(1..5).ok_or(87_u32)?.copy_from_slice(
        &u32::try_from(bytes.len())
            .map_err(|_| 87_u32)?
            .to_le_bytes(),
    );
    write(output, &header)?;
    write(output, bytes)?;
    diff.terminal
        .write(diff.frames.emit_model(&mut diff.model, repaint)?);
    diff.native_seeded = true;
    core::mem::swap(old, new);
    Ok(true)
}
/// First buffer row to read when nothing predicts the rows that left the window:
/// one window above the old top, where a shifted buffer retains them.
fn unpredicted_top(old: &Snapshot) -> u16 {
    old.viewport.top.saturating_sub(old.viewport.rows())
}
// The Surface owns viewport dimensions, as with ConPTY. Console applications may
// resize their backing buffer, but a window resize must remain inside the Surface.
fn fit_viewport(console: HANDLE, old: &Snapshot) -> Result<(), u32> {
    // SAFETY: Live borrowed console; validated dimensions fit in signed coordinates.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = zeroed();
        info.cbSize = u32::try_from(size_of_val(&info)).map_err(|_| 87_u32)?;
        if GetConsoleScreenBufferInfoEx(console, &raw mut info) == 0 {
            return Err(GetLastError());
        }
        let cols = i16::try_from(old.viewport.columns()).map_err(|_| 87_u32)?;
        let rows = i16::try_from(old.viewport.rows()).map_err(|_| 87_u32)?;
        let v = info.srWindow;
        if v.Right - v.Left + 1 == cols && v.Bottom - v.Top + 1 == rows {
            return Ok(());
        }
        let size = COORD {
            X: info.dwSize.X.max(cols),
            Y: info.dwSize.Y.max(rows),
        };
        if (size.X != info.dwSize.X || size.Y != info.dwSize.Y)
            && SetConsoleScreenBufferSize(console, size) == 0
        {
            return Err(GetLastError());
        }
        let left = v.Left.min(size.X - cols);
        let top = v.Top.min(size.Y - rows);
        let window = SMALL_RECT {
            Left: left,
            Top: top,
            Right: left + cols - 1,
            Bottom: top + rows - 1,
        };
        if SetConsoleWindowInfo(console, 1, &raw const window) == 0 {
            return Err(GetLastError());
        }
    }
    Ok(())
}
fn trace_note(trace: &str, note: core::fmt::Arguments<'_>) -> Result<(), u32> {
    if !trace.is_empty() {
        let mut log = v7_platform_windows::read_file(trace).unwrap_or_default();
        let mut line = alloc::string::String::new();
        let _ = writeln!(line, "ticks={} {note}", v7_platform_windows::fonts::ticks());
        log.extend_from_slice(line.as_bytes());
        if log.len() < 16 * 1024 * 1024 {
            v7_platform_windows::write_file(trace, &log)?;
        }
    }
    Ok(())
}
fn trace_frame(trace: &str, new: &Snapshot, first: bool, repaint: bool) -> Result<(), u32> {
    if !trace.is_empty() {
        let mut log = v7_platform_windows::read_file(trace).unwrap_or_default();
        let mut line = alloc::string::String::new();
        let _ = writeln!(
            line,
            "ticks={} buffer={}x{} window={:?} cursor={:?} dy={:?} first={first} repaint={repaint}",
            v7_platform_windows::fonts::ticks(),
            new.columns,
            new.rows,
            new.viewport,
            new.cursor,
            Some(0_i32)
        );
        log.extend_from_slice(line.as_bytes());
        if log.len() < 16 * 1024 * 1024 {
            v7_platform_windows::write_file(trace, &log)?;
        }
    }
    Ok(())
}
fn read(console: HANDLE, snapshot: &mut Snapshot, previous_top: u16) -> Result<(), u32> {
    // SAFETY: POD console structures with correctly initialized size fields.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = zeroed();
        info.cbSize =
            u32::try_from(size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>()).map_err(|_| 87_u32)?;
        if GetConsoleScreenBufferInfoEx(console, &raw mut info) == 0 {
            return Err(GetLastError());
        }
        if info.dwSize.X != i16::try_from(snapshot.columns).map_err(|_| 87_u32)?
            || info.dwSize.Y != i16::try_from(snapshot.rows).map_err(|_| 87_u32)?
        {
            *snapshot = Snapshot::new(
                u16::try_from(info.dwSize.X).map_err(|_| 87_u32)?,
                u16::try_from(info.dwSize.Y).map_err(|_| 87_u32)?,
            )
            .map_err(|_| 87_u32)?;
        }
        let v = info.srWindow;
        if v.Left < 0
            || v.Top < 0
            || v.Right >= info.dwSize.X
            || v.Bottom >= info.dwSize.Y
            || v.Left > v.Right
            || v.Top > v.Bottom
        {
            return Err(87);
        }
        snapshot.viewport = Rect {
            left: u16::try_from(v.Left).map_err(|_| 87_u32)?,
            top: u16::try_from(v.Top).map_err(|_| 87_u32)?,
            right: u16::try_from(v.Right).map_err(|_| 87_u32)?,
            bottom: u16::try_from(v.Bottom).map_err(|_| 87_u32)?,
        };
        read_cells(console, snapshot, previous_top, info.dwSize.X)?;
        validate_sample(console, &info)?;
        snapshot.attributes = info.wAttributes;
        snapshot.cursor.column =
            u16::try_from(info.dwCursorPosition.X.max(0)).map_err(|_| 87_u32)?;
        snapshot.cursor.row = u16::try_from(info.dwCursorPosition.Y.max(0)).map_err(|_| 87_u32)?;
        let mut cursor: CONSOLE_CURSOR_INFO = zeroed();
        if GetConsoleCursorInfo(console, &raw mut cursor) == 0 {
            return Err(GetLastError());
        }
        snapshot.cursor.visible = cursor.bVisible != 0;
        snapshot.cursor.size = Some(cursor.dwSize);
        snapshot.cursor.shape = if cursor.dwSize < 30 {
            Shape::Underline
        } else {
            Shape::Block
        };
        for (rgb, color) in snapshot.palette.iter_mut().zip(info.ColorTable) {
            *rgb = {
                let [r, g, b, _] = color.to_le_bytes();
                [r, g, b]
            };
        }
    }
    Ok(())
}
fn validate_sample(console: HANDLE, info: &CONSOLE_SCREEN_BUFFER_INFOEX) -> Result<(), u32> {
    // SAFETY: Live borrowed console and initialized writable metadata.
    let v = info.srWindow;
    let mut after: CONSOLE_SCREEN_BUFFER_INFOEX = unsafe { zeroed() };
    after.cbSize = info.cbSize;
    if unsafe { GetConsoleScreenBufferInfoEx(console, &raw mut after) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    if after.dwSize.X != info.dwSize.X
        || after.dwSize.Y != info.dwSize.Y
        || after.srWindow.Left != v.Left
        || after.srWindow.Top != v.Top
        || after.srWindow.Right != v.Right
        || after.srWindow.Bottom != v.Bottom
        || after.dwCursorPosition.X != info.dwCursorPosition.X
        || after.dwCursorPosition.Y != info.dwCursorPosition.Y
    {
        return Err(1237);
    }
    Ok(())
}
enum Command {
    Pause,
    Snapshot,
    None,
    Input,
    Resize(u16, u16),
}
fn command(
    input: HANDLE,
    keyboard: HANDLE,
    wake: &crate::scraper_wake::Wake,
    snapshot: &mut Vec<u8>,
) -> Result<Command, u32> {
    let Some(kind) = wake.take()? else {
        return Ok(Command::None);
    };
    let mut packet = [0_u8; 4096];
    let mut header = [0_u8; 4];
    exact(input, &mut header)?;
    let length = u32::from_le_bytes(header) as usize;
    let bytes = packet.get_mut(..length).ok_or(87_u32)?;
    exact(input, bytes)?;
    let result = match kind {
        0 => {
            keys(keyboard, bytes)?;
            Command::Input
        }
        1 if length == 4 => {
            let c = u16::from_le_bytes(
                bytes
                    .get(..2)
                    .ok_or(87_u32)?
                    .try_into()
                    .map_err(|_| 87_u32)?,
            );
            let r = u16::from_le_bytes(
                bytes
                    .get(2..4)
                    .ok_or(87_u32)?
                    .try_into()
                    .map_err(|_| 87_u32)?,
            );
            Command::Resize(c, r)
        }
        2 if length == 1 => Command::Pause,
        3 if !bytes.is_empty() => {
            snapshot.clear();
            snapshot.extend_from_slice(bytes);
            Command::Snapshot
        }
        _ => return Err(87),
    };
    wake.consumed();
    Ok(result)
}
fn exact(pipe: HANDLE, bytes: &mut [u8]) -> Result<(), u32> {
    let mut offset = 0;
    while offset < bytes.len() {
        let tail = bytes.get_mut(offset..).ok_or(87_u32)?;
        let mut count = 0;
        // SAFETY: Synchronous pipe read into the exact remaining writable slice.
        if unsafe {
            ReadFile(
                pipe,
                tail.as_mut_ptr(),
                u32::try_from(tail.len()).map_err(|_| 87_u32)?,
                &raw mut count,
                ptr::null_mut(),
            )
        } == 0
            || count == 0
        {
            return Err(109);
        }
        offset += count as usize;
    }
    Ok(())
}

fn keys(keyboard: HANDLE, bytes: &[u8]) -> Result<(), u32> {
    // Keyboard events arrive as win32-input-mode records. Pastes and terminal
    // replies are literal text, which may contain `ESC [` and `_` (a bracketed
    // paste of `XDG_RUNTIME_DIR`): only a complete record is a key.
    let text = |unit: u16| {
        let (key, scan) = crate::console_input::text_key(unit);
        record(keyboard, [key, scan, u32::from(unit), 1, 0, 1])?;
        record(keyboard, [key, scan, u32::from(unit), 0, 0, 1])
    };
    v7_backend_scraper::input::decode(bytes, |input| match input {
        v7_backend_scraper::input::Input::Record(values) => {
            record(keyboard, values)?;
            crate::console_input::text_release(values).map_or(Ok(()), |up| record(keyboard, up))
        }
        v7_backend_scraper::input::Input::Text(chunk) => chunk.encode_utf16().try_for_each(text),
        v7_backend_scraper::input::Input::Invalid => text(0xfffd),
    })
}
fn record(keyboard: HANDLE, values: [u32; 6]) -> Result<(), u32> {
    let mode = || {
        let mut mode = 0;
        // SAFETY: The console input handle is live; the mode is the console's current input mode.
        (unsafe { GetConsoleMode(keyboard, &raw mut mode) } != 0).then_some(mode)
    };
    if let crate::console_input::Delivery::Signal(event) =
        crate::console_input::delivery(values, mode)
    {
        // SAFETY: Agent and child share this console; agent ignores the broadcast.
        if unsafe { GenerateConsoleCtrlEvent(event, 0) } == 0 {
            return Err(unsafe { GetLastError() });
        }
        return Ok(());
    }
    let input = crate::console_input::key_record(values).ok_or(87_u32)?;
    // SAFETY: The console handle is live and the tagged record is initialized.
    unsafe {
        let mut count = 0;
        if WriteConsoleInputW(keyboard, &raw const input, 1, &raw mut count) == 0 || count != 1 {
            return Err(GetLastError());
        }
    }
    Ok(())
}

fn read_cells(
    console: HANDLE,
    snapshot: &mut Snapshot,
    previous_top: u16,
    _width: i16,
) -> Result<(), u32> {
    let top = previous_top.min(snapshot.viewport.top);
    let bottom = snapshot.viewport.bottom;
    read_rows(console, snapshot, top, bottom)
}
/// Read whole buffer rows `first..=last` into the snapshot's own storage.
fn read_rows(console: HANDLE, snapshot: &mut Snapshot, first: u16, last: u16) -> Result<(), u32> {
    let width = i16::try_from(snapshot.columns).map_err(|_| 87_u32)?;
    if last >= snapshot.rows {
        return Err(87);
    }
    // SAFETY: Each destination slice covers exactly the clamped rectangle.
    unsafe {
        // At most 32 KiB per read: below Win7's observed ~52 KiB failure boundary.
        let chunk_rows =
            u16::try_from((8192 / u32::from(snapshot.columns)).max(1)).map_err(|_| 87_u32)?;
        let mut top = first;
        while top <= last {
            let bottom = (top + chunk_rows - 1).min(last);
            let start = usize::from(top) * usize::from(snapshot.columns);
            let end = usize::from(bottom + 1) * usize::from(snapshot.columns);
            let cells = snapshot.cells.get_mut(start..end).ok_or(87_u32)?;
            let mut rect = SMALL_RECT {
                Left: 0,
                Top: i16::try_from(top).map_err(|_| 87_u32)?,
                Right: width - 1,
                Bottom: i16::try_from(bottom).map_err(|_| 87_u32)?,
            };
            let expected = rect;
            if ReadConsoleOutputW(
                console,
                cells.as_mut_ptr().cast(),
                COORD {
                    X: width,
                    Y: i16::try_from(bottom - top + 1).map_err(|_| 87_u32)?,
                },
                COORD { X: 0, Y: 0 },
                &raw mut rect,
            ) == 0
            {
                return Err(GetLastError());
            }
            if rect.Top != expected.Top
                || rect.Bottom != expected.Bottom
                || rect.Left != expected.Left
                || rect.Right != expected.Right
            {
                return Err(87);
            }
            top = bottom + 1;
        }
    }
    Ok(())
}

/// Start the suspended agent outside a tab job this process may be in (a
/// Voyager7 started from a Windows 7 tab), which the agent could not leave
/// for its own job; inside it when that job does not allow leaving it.
/// `GetLastError` holds the failure.
unsafe fn start_agent(
    path: &[u16],
    line: &mut [u16],
    startup: &STARTUPINFOW,
    process: &mut PROCESS_INFORMATION,
) -> bool {
    for flags in crate::scraper_job::agent_attempts(
        CREATE_NEW_CONSOLE | CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT,
    ) {
        // SAFETY: The caller's terminated path and command line and its
        // startup information (with a live attribute list) outlive the call.
        let created = unsafe {
            CreateProcessW(
                path.as_ptr(),
                line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                flags,
                ptr::null(),
                ptr::null(),
                startup,
                process,
            )
        } != 0;
        // ERROR_ACCESS_DENIED: a job that does not allow leaving it.
        // SAFETY: Reads this thread's last error.
        if created || unsafe { GetLastError() } != 5 {
            return created;
        }
    }
    false
}

pub(super) fn create_job() -> Result<Handle, u32> {
    // SAFETY: Anonymous non-inheritable job with a POD limits structure.
    unsafe {
        let job = Handle(CreateJobObjectW(ptr::null(), ptr::null()));
        if job.0.is_null() {
            return Err(GetLastError());
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        limits.BasicLimitInformation.LimitFlags = crate::scraper_job::LIMITS;
        if SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            ptr::from_ref(&limits).cast(),
            u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).map_err(|_| 87_u32)?,
        ) == 0
        {
            return Err(GetLastError());
        }
        Ok(job)
    }
}

pub(super) fn executable_path() -> Result<(Vec<u16>, alloc::string::String), u32> {
    let mut path = vec![0_u16; 32768];
    // SAFETY: Path buffer has the advertised capacity.
    let count = unsafe { GetModuleFileNameW(ptr::null_mut(), path.as_mut_ptr(), 32768) } as usize;
    if count == 0 || count >= path.len() {
        return Err(87);
    }
    path.truncate(count);
    let exe = alloc::string::String::from_utf16_lossy(&path);
    Ok((path, exe))
}

/// Headless transport diagnostic; saves the exact emitted VT and process status.
/// # Errors
/// Returns startup or diagnostic-file errors.
pub fn probe(path: &str) -> Result<(), u32> {
    let start = v7_platform_windows::fonts::ticks();
    let command = v7_platform_windows::fonts::environment("V7_SCRAPER_COMMAND");
    let command = if command.is_empty() {
        "cmd.exe /d /c echo B7_SCRAPER_WORKS"
    } else {
        &command
    };
    let mut backend = crate::ConPty::start_selected(
        command,
        80,
        24,
        ptr::null_mut(),
        0,
        crate::Preference::Scraper,
    )?;
    let mut bytes = vec![0; 1024 * 1024];
    let mut count = 0;
    for _ in 0..500 {
        count += backend.drain(bytes.get_mut(count..).ok_or(8_u32)?);
        if backend.finished() {
            break;
        }
        // SAFETY: Diagnostic process yields while its reader collects output.
        unsafe {
            Sleep(10);
        }
    }
    let report = format!(
        "exit={:?} bytes={count} elapsed_us={}\r\n",
        backend.exit_code(),
        v7_platform_windows::fonts::elapsed_us(start)
    );
    v7_platform_windows::write_file(&format!("{path}.status"), report.as_bytes())?;
    v7_platform_windows::write_file(path, bytes.get(..count).ok_or(8_u32)?)
}

fn save_snapshot(console: HANDLE, path: &[u8]) -> Result<(), u32> {
    let path = core::str::from_utf8(path).map_err(|_| 87_u32)?;
    // SAFETY: Initialized metadata query for diagnostic buffer allocation.
    let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = unsafe { zeroed() };
    info.cbSize = u32::try_from(size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>()).map_err(|_| 87_u32)?;
    // SAFETY: Console handle and writable structure are live.
    if unsafe { GetConsoleScreenBufferInfoEx(console, &raw mut info) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let mut snapshot = Snapshot::new(
        u16::try_from(info.dwSize.X).map_err(|_| 87_u32)?,
        u16::try_from(info.dwSize.Y).map_err(|_| 87_u32)?,
    )
    .map_err(|_| 87_u32)?;
    read(console, &mut snapshot, 0)?;
    let mut bytes = Vec::with_capacity(16 + snapshot.cells.len() * 4);
    for value in [
        snapshot.columns,
        snapshot.rows,
        snapshot.viewport.top,
        snapshot.viewport.rows(),
        snapshot.cursor.column,
        snapshot.cursor.row,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for cell in &snapshot.cells {
        bytes.extend_from_slice(&cell.character.to_le_bytes());
        bytes.extend_from_slice(&cell.attributes.to_le_bytes());
    }
    v7_platform_windows::write_file(path, &bytes)
}

fn diagnostic_host() {
    let path = v7_platform_windows::fonts::environment("V7_SCRAPER_DIAGNOSTIC");
    if path.is_empty() {
        return;
    }
    // SAFETY: Thread id belongs to our console window; query handle is uniquely owned.
    unsafe {
        let window = windows_sys::Win32::System::Console::GetConsoleWindow();
        let id = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            window,
            ptr::null_mut(),
        );
        let thread = Handle(windows_sys::Win32::System::Threading::OpenThread(
            windows_sys::Win32::System::Threading::THREAD_QUERY_LIMITED_INFORMATION,
            0,
            id,
        ));
        if !thread.0.is_null() {
            let pid = windows_sys::Win32::System::Threading::GetProcessIdOfThread(thread.0);
            let _ = v7_platform_windows::write_file(
                &format!("{path}.host"),
                format!("{pid}").as_bytes(),
            );
        }
    }
}

fn agent_command(
    exe: &str,
    command: &str,
    cols: u16,
    rows: u16,
    input: HANDLE,
    output: HANDLE,
    win7_vt: bool,
) -> Result<Vec<u16>, u32> {
    let command = v7_backend_scraper::input::quote(command);
    let vt = if win7_vt { "vt" } else { "native" };
    let line: Vec<u16> = format!(
        "\"{exe}\" --v7-console-agent {cols} {rows} {} {} {command} {vt}",
        input as usize, output as usize
    )
    .encode_utf16()
    .chain(Some(0))
    .collect();
    if line.len() > 32767 {
        return Err(87);
    }
    Ok(line)
}
