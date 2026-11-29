//! How a console agent ends its console's programs when its tab closes.
//!
//! Windows sends `CTRL_CLOSE_EVENT` to every program in a console whose window
//! is closed, and that is what lets PowerShell, bash and zsh save their
//! history. The agent's console window is hidden, so when Voyager7 closes the
//! tab (the agent's input pipe ends) the agent closes that window itself with
//! `WM_CLOSE`. It keeps serving the console while the programs end, so a
//! hooked shell writing on its way out is never stalled, and it exits once the
//! shell has, or when the grace period is over.
//!
//! Conhost asks the programs newest first, so the shell hears before the
//! agent, which allocated the console. Windows ends a process as soon as its
//! close handler returns, so the agent's handler still waits for the shell
//! (bounded): a Voyager7 that sees the agent gone ends what is left.

/// The pipe errors that mean Voyager7 closed the tab: broken pipe, no
/// process on the other end, pipe not connected.
#[must_use]
pub(crate) const fn tab_closed(error: u32) -> bool {
    matches!(error, 109 | 232 | 233)
}

/// How long the agent serves a closing console before it gives up on its
/// programs. Above Windows' own 5 s for a close handler, below Voyager7's
/// grace (`windows::CLOSE_GRACE_MS`), so the agent ends first.
pub(crate) const GRACE_MS: u64 = 6000;

/// The agent's close handler waits this long for the shell: under the 5 s
/// Windows gives a close handler before it ends the process anyway.
pub(crate) const HANDLER_MS: u32 = 4500;

/// The pump's wait while a console closes: short, because no more input
/// arrives to wake it, and the shell's exit is checked between waits.
#[must_use]
pub(crate) fn closing_wait_ms(now: u64, deadline: u64, normal: u32) -> u32 {
    let left = u32::try_from(deadline.saturating_sub(now)).unwrap_or(u32::MAX);
    normal.min(50).min(left)
}

#[cfg(windows)]
pub(crate) use agent::{close_window, control, finish, watch};

#[cfg(windows)]
mod agent {
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use windows_sys::Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        System::{
            Console::{CTRL_CLOSE_EVENT, GetConsoleWindow},
            Threading::WaitForSingleObject,
        },
        UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE},
    };

    /// The program the agent started, for the close handler; 0 until then.
    static CHILD: AtomicUsize = AtomicUsize::new(0);
    /// The console window was closed once already.
    static CLOSED: AtomicBool = AtomicBool::new(false);

    /// Remember the agent's program for the close handler. The handle stays
    /// open for the agent's lifetime (`serve` owns it until the process ends).
    pub(crate) fn watch(child: HANDLE) {
        CHILD.store(child as usize, Ordering::Release);
    }

    /// Close the agent's console window: conhost then sends
    /// `CTRL_CLOSE_EVENT` to each of its programs.
    pub(crate) fn close_window() {
        CLOSED.store(true, Ordering::Release);
        // SAFETY: Queries this process's console; posting carries no borrowed data.
        unsafe {
            let window = GetConsoleWindow();
            if !window.is_null() {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
        }
    }

    /// The agent's console control handler. Ctrl+C and Ctrl+Break are meant
    /// for the shell and ignored here. On close, wait for the shell first:
    /// Windows ends this process when the handler returns.
    pub(crate) unsafe extern "system" fn control(event: u32) -> i32 {
        let child = CHILD.load(Ordering::Acquire);
        if event == CTRL_CLOSE_EVENT && child != 0 {
            // SAFETY: The child handle stays open for the agent's lifetime.
            unsafe {
                WaitForSingleObject(child as HANDLE, super::HANDLER_MS);
            }
        }
        1
    }

    /// The pump stopped without the shell exiting (Voyager7 went away, or an
    /// agent error): close the console's programs and wait for the shell,
    /// bounded. Nothing is served meanwhile; Windows ends a program that
    /// does not finish in time. A console already closing had its grace.
    pub(crate) fn finish(child: HANDLE) {
        // SAFETY: A live process handle owned by the caller.
        unsafe {
            if CLOSED.load(Ordering::Acquire) || WaitForSingleObject(child, 0) == WAIT_OBJECT_0 {
                return;
            }
            close_window();
            WaitForSingleObject(child, u32::try_from(super::GRACE_MS).unwrap_or(6000));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GRACE_MS, HANDLER_MS, closing_wait_ms, tab_closed};

    #[test]
    fn only_a_gone_voyager7_closes_the_console() {
        assert!(tab_closed(109)); // ERROR_BROKEN_PIPE
        assert!(tab_closed(232)); // ERROR_NO_DATA
        assert!(tab_closed(233)); // ERROR_PIPE_NOT_CONNECTED
        assert!(!tab_closed(87));
        assert!(!tab_closed(1460));
    }

    #[test]
    fn a_closing_console_is_checked_often_and_never_past_its_deadline() {
        assert_eq!(closing_wait_ms(1000, 7000, 256), 50);
        assert_eq!(closing_wait_ms(6990, 7000, 256), 10);
        assert_eq!(closing_wait_ms(8000, 7000, 256), 0);
        assert_eq!(closing_wait_ms(1000, 7000, 16), 16);
    }

    #[test]
    fn the_agent_ends_before_voyager7_gives_up_on_it() {
        // Windows gives a close handler 5 s; the agent's handler returns first.
        assert!(HANDLER_MS < 5000);
        assert!(GRACE_MS > 5000);
        assert!(GRACE_MS < u64::from(crate::CLOSE_GRACE_MS));
    }
}
