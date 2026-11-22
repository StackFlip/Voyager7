//! Backstop that hides the agent's console window again whenever it is shown.
//!
//! The hook keeps console clients from showing the window (`v7_hook::console_window`),
//! but a process the hook never reached, or any other program on the desktop, still
//! can. An out-of-context `WinEvent` hook for `EVENT_OBJECT_SHOW` wakes a parked
//! thread only when some window on the desktop is shown, so the watch costs nothing
//! while the desktop is idle. It hides without activating anything.
//!
//! The hook can't be narrowed to conhost's thread or process: a cross-thread
//! `ShowWindow` raises the event on the caller's thread (seen on Win7, where an
//! outside `ShowWindow` was missed by a hook on the console window's own thread).

/// Whether an `EVENT_OBJECT_SHOW` for `window`'s `object`/`child` is the console
/// window itself being shown (`OBJID_WINDOW`, `CHILDID_SELF`), not its caret or
/// scroll bars.
#[must_use]
pub(crate) const fn rehides(window: usize, console: usize, object: i32, child: i32) -> bool {
    window != 0 && window == console && object == 0 && child == 0
}

#[cfg(windows)]
mod watch {
    use core::{
        ffi::c_void,
        ptr,
        sync::atomic::{AtomicUsize, Ordering},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND},
        System::{
            Console::GetConsoleWindow,
            Threading::{CreateThread, STACK_SIZE_PARAM_IS_A_RESERVATION},
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            WindowsAndMessaging::{
                DispatchMessageW, EVENT_OBJECT_SHOW, GetMessageW, IsWindowVisible, MSG, SW_HIDE,
                ShowWindow, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            },
        },
    };

    static CONSOLE: AtomicUsize = AtomicUsize::new(0);

    /// Start the watch on this process's console window, if it has one. Best effort:
    /// without it the hook still keeps hooked clients from showing the window.
    pub(crate) fn start() {
        // SAFETY: Queries this process's console; the thread owns no borrowed state.
        unsafe {
            let window = GetConsoleWindow();
            if window.is_null() {
                return;
            }
            CONSOLE.store(window as usize, Ordering::Release);
            let thread = CreateThread(
                ptr::null(),
                64 * 1024,
                Some(run),
                ptr::null(),
                STACK_SIZE_PARAM_IS_A_RESERVATION,
                ptr::null_mut(),
            );
            if !thread.is_null() {
                CloseHandle(thread);
            }
        }
    }

    unsafe extern "system" fn run(_: *mut c_void) -> u32 {
        let window = CONSOLE.load(Ordering::Acquire) as HWND;
        // SAFETY: The console window outlives the agent; the hook is removed when
        // this thread ends with the process, and the message loop serves it.
        unsafe {
            let hook = SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                ptr::null_mut(),
                Some(shown),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if hook.is_null() {
                return 1;
            }
            // Shown before the watch began.
            if IsWindowVisible(window) != 0 {
                ShowWindow(window, SW_HIDE);
            }
            let mut message: MSG = core::mem::zeroed();
            while GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&raw const message);
            }
        }
        0
    }

    unsafe extern "system" fn shown(
        _: HWINEVENTHOOK,
        _: u32,
        window: HWND,
        object: i32,
        child: i32,
        _: u32,
        _: u32,
    ) {
        if super::rehides(
            window as usize,
            CONSOLE.load(Ordering::Acquire),
            object,
            child,
        ) {
            // SAFETY: The agent's own console window; SW_HIDE activates nothing.
            unsafe {
                ShowWindow(window, SW_HIDE);
            }
        }
    }
}
#[cfg(windows)]
pub(crate) use watch::start;

#[cfg(test)]
mod tests {
    use super::rehides;

    // WinUser.h: OBJID_WINDOW 0, OBJID_VSCROLL -5, OBJID_CARET -8, CHILDID_SELF 0.
    const CONSOLE: usize = 0x0002_01b6;

    #[test]
    fn the_console_window_itself_is_hidden_again() {
        assert!(rehides(CONSOLE, CONSOLE, 0, 0));
    }

    #[test]
    fn its_parts_and_other_windows_on_the_thread_are_left_alone() {
        assert!(!rehides(CONSOLE, CONSOLE, -8, 0), "caret");
        assert!(!rehides(CONSOLE, CONSOLE, -5, 0), "scroll bar");
        assert!(!rehides(CONSOLE, CONSOLE, 0, 3), "a child element");
        assert!(!rehides(0x0002_01c0, CONSOLE, 0, 0), "another window");
        assert!(!rehides(0, 0, 0, 0), "no console");
    }
}
