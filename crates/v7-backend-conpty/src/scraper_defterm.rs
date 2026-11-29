//! The console agent the default-terminal hook starts in place of a console
//! program (ADR 0015, "Agent" and "Fallback"), and Voyager7's side of taking
//! it over.
//!
//! `voyager7.exe --v7-defterm-agent <image> <command line> [--class/--config]`
//! runs with a hidden console. It makes the pipes a Win7 tab talks through,
//! starts `voyager7.exe [--class/--config] --v7-agent=…` (which joins the
//! running instance or opens a first window) and waits until that Voyager7
//! holds the pipes. Then it serves the console like any tab's agent. If no
//! Voyager7 takes it, the console window is shown and the program runs there.
use crate::windows::Handle;
use alloc::{format, string::String, vec::Vec};
use core::{mem::zeroed, ptr};
use v7_core::default_terminal::Agent;
use windows_sys::Win32::{
    Foundation::{
        DUPLICATE_CLOSE_SOURCE, DUPLICATE_SAME_ACCESS, DuplicateHandle, GetLastError, HANDLE,
        WAIT_OBJECT_0,
    },
    System::{
        Console::{GetConsoleWindow, SetConsoleTitleW},
        JobObjects::AssignProcessToJobObject,
        Threading::{
            CreateEventW, CreateProcessW, GetCurrentProcess, GetCurrentProcessId,
            GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_DUP_HANDLE, PROCESS_INFORMATION,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, STARTUPINFOW, SetEvent, WaitForMultipleObjects,
            WaitForSingleObject,
        },
    },
    UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
    },
};

/// How long the agent waits for a Voyager7 to take its console.
const ADOPTION_MS: u32 = 20_000;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub(super) fn run(args: &[String]) -> Result<u32, u32> {
    let image = args.get(2).ok_or(87_u32)?;
    let command = args.get(3).ok_or(87_u32)?;
    let forward = args.get(4..).unwrap_or_default();
    crate::scraper::allocate()?;
    let Some((input, output)) = adopted(forward) else {
        return fallback(image, command);
    };
    // Closing the tab terminates this agent; the job then ends the program
    // and everything it started, as the GUI's job does for its own tabs.
    if let Ok(job) = crate::scraper::create_job() {
        // SAFETY: Our own process into our new job; the handle lives as long
        // as this process (it is never closed).
        if unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) } != 0 {
            core::mem::forget(job);
        } else {
            v7_platform_windows::trace(format_args!(
                "default terminal: agent job unavailable (error {})",
                // SAFETY: Reads the failed call's error.
                unsafe { GetLastError() }
            ));
        }
    }
    // Never closed: the input wake thread may still be blocked in a
    // synchronous ReadFile on it when the program has exited, and closing a
    // synchronous handle waits for that read, which waits for Voyager7, which
    // waits for this process to end. The process exit closes both.
    let (raw_input, raw_output) = (input.0, output.0);
    core::mem::forget(input);
    core::mem::forget(output);
    crate::scraper::serve(&crate::scraper::Served {
        size: (80, 24),
        input: raw_input,
        output: raw_output,
        command,
        application: Some(image),
        prepare: false,
        vt: Some("vt"),
    })
}

/// Make the pipes, start a Voyager7 to take them, and wait until it has. The
/// agent's own pipe ends on success; `None` when no Voyager7 took them.
fn adopted(forward: &[String]) -> Option<(Handle, Handle)> {
    let (input_read, input_write) = crate::windows::pipe().ok()?;
    let (output_read, output_write) = crate::windows::pipe().ok()?;
    // SAFETY: An unnamed manual-reset event, not inheritable.
    let event = Handle(unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) });
    if event.0.is_null() {
        return None;
    }
    let agent = Agent {
        // SAFETY: No preconditions.
        pid: unsafe { GetCurrentProcessId() },
        event: event.0 as u64,
        input: input_write.0 as u64,
        output: output_read.0 as u64,
    };
    let (_, exe) = crate::scraper::executable_path().ok()?;
    let mut line = format!("\"{exe}\"");
    for word in forward {
        line.push(' ');
        line.push_str(&v7_backend_scraper::input::quote(word));
    }
    line.push(' ');
    line.push_str(&agent.argument());
    let gui = start(&exe, &line)?;
    let taken = wait(&event, &gui);
    if taken {
        // Voyager7 duplicated these ends out with DUPLICATE_CLOSE_SOURCE:
        // the values are no longer ours to close.
        core::mem::forget(input_write);
        core::mem::forget(output_read);
        Some((input_read, output_write))
    } else {
        // Keep the ends open: a value closed here could be reused by another
        // handle that a late Voyager7 would then take.
        core::mem::forget(input_write);
        core::mem::forget(output_read);
        None
    }
}

/// Start a Voyager7 that may take the foreground: this agent was started by
/// the foreground program (Explorer after a click) and passes that on.
fn start(exe: &str, line: &str) -> Option<Handle> {
    let exe = wide(exe);
    let mut line = wide(line);
    // SAFETY: Plain data structures; terminated strings live through the call.
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
        let mut startup: STARTUPINFOW = zeroed();
        startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).ok()?;
        let mut process: PROCESS_INFORMATION = zeroed();
        if CreateProcessW(
            exe.as_ptr(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            0,
            ptr::null(),
            ptr::null(),
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            v7_platform_windows::trace(format_args!(
                "default terminal: Voyager7 did not start (error {})",
                GetLastError()
            ));
            return None;
        }
        drop(Handle(process.hThread));
        Some(Handle(process.hProcess))
    }
}

/// Wait for the event. A Voyager7 that handed the request to the running
/// instance exits with 0 first; one that failed exits with an error.
fn wait(event: &Handle, gui: &Handle) -> bool {
    let handles = [event.0, gui.0];
    // SAFETY: Two live handles owned by the caller.
    let first = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, ADOPTION_MS) };
    if first == WAIT_OBJECT_0 {
        return true;
    }
    if first != WAIT_OBJECT_0 + 1 {
        return false;
    }
    let mut code = 1;
    // SAFETY: A finished process's exit code into a local.
    unsafe { GetExitCodeProcess(gui.0, &raw mut code) };
    // SAFETY: Live event.
    code == 0 && unsafe { WaitForSingleObject(event.0, ADOPTION_MS) } == WAIT_OBJECT_0
}

/// No Voyager7 took the console: show it and run the program in it.
fn fallback(image: &str, command: &str) -> Result<u32, u32> {
    v7_platform_windows::trace(format_args!(
        "default terminal: no Voyager7 took the console; running {image} in it"
    ));
    let image = wide(image);
    let mut line = wide(command);
    // SAFETY: Our own console window; terminated strings; plain structures.
    unsafe {
        SetConsoleTitleW(image.as_ptr());
        let window = GetConsoleWindow();
        ShowWindow(window, SW_SHOWNORMAL);
        SetForegroundWindow(window);
        let mut startup: STARTUPINFOW = zeroed();
        startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).map_err(|_| 87_u32)?;
        let mut process: PROCESS_INFORMATION = zeroed();
        if CreateProcessW(
            image.as_ptr(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            0,
            ptr::null(),
            ptr::null(),
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            return Err(GetLastError());
        }
        drop(Handle(process.hThread));
        let child = Handle(process.hProcess);
        WaitForSingleObject(child.0, INFINITE);
        let mut code = 0;
        GetExitCodeProcess(child.0, &raw mut code);
        Ok(code)
    }
}

/// Voyager7's side: open the agent, check it is a `voyager7.exe`, take its
/// pipe ends and tell it. Returns the agent process (the tab's child), the
/// input pipe to write and the output pipe to read.
pub(super) fn take(agent: &Agent) -> Result<(Handle, Handle, Handle), u32> {
    // SAFETY: Opens by id; the handle is owned by the returned value.
    let process = Handle(unsafe {
        OpenProcess(
            PROCESS_DUP_HANDLE
                | PROCESS_TERMINATE
                | PROCESS_SYNCHRONIZE
                | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            agent.pid,
        )
    });
    if process.0.is_null() {
        // SAFETY: Reads the failed call's error.
        return Err(unsafe { GetLastError() });
    }
    if !is_voyager7(&process) {
        return Err(5);
    }
    let duplicate = |value: u64, close: bool| -> Result<Handle, u32> {
        let mut copy = ptr::null_mut();
        // SAFETY: A handle value in the agent's table into ours.
        let ok = unsafe {
            DuplicateHandle(
                process.0,
                value as HANDLE,
                GetCurrentProcess(),
                &raw mut copy,
                0,
                0,
                DUPLICATE_SAME_ACCESS | if close { DUPLICATE_CLOSE_SOURCE } else { 0 },
            )
        } != 0;
        if ok {
            Ok(Handle(copy))
        } else {
            // SAFETY: Reads the failed call's error.
            Err(unsafe { GetLastError() })
        }
    };
    let event = duplicate(agent.event, false)?;
    let input = duplicate(agent.input, true)?;
    let output = duplicate(agent.output, true)?;
    // SAFETY: Our copy of the agent's event.
    if unsafe { SetEvent(event.0) } == 0 {
        // SAFETY: Reads the failed call's error.
        return Err(unsafe { GetLastError() });
    }
    Ok((process, input, output))
}

fn is_voyager7(process: &Handle) -> bool {
    let mut path = [0_u16; 1024];
    let mut length = 1024_u32;
    // SAFETY: Bounded output; limited-query handle.
    let ok =
        unsafe { QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &raw mut length) }
            != 0;
    let name = String::from_utf16_lossy(path.get(..length as usize).unwrap_or_default());
    ok && name
        .rsplit_once('\\')
        .is_some_and(|(_, file)| file.eq_ignore_ascii_case("voyager7.exe"))
}
