//! Keep the application loop going while a modal loop pumps this thread's
//! messages: a menu, a window move or resize, the system menu, a message
//! box. Windows runs those loops inside the window procedure, so the
//! application loop, which reads output and presents frames after each
//! message, waits until they end. A shell starting behind its right-click
//! menu printed nothing until the menu closed. Windows Terminal keeps drawing
//! while its menus are open.
//!
//! The application delivers each message with a tick (`Dispatch::deliver`)
//! that borrows nothing the message is using. A wake that a nested loop
//! dispatches to one of our windows runs that tick, which reads output and
//! presents as the application loop would.
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering};

/// The tick while a delivery runs (a `*mut &mut dyn FnMut()` on the
/// delivering stack frame), else null.
static TICK: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// The thread that installed `TICK`; other threads never run it.
static THREAD: AtomicU32 = AtomicU32::new(0);
/// The delivered message itself, which is not nested in anything.
static OUTER_WINDOW: AtomicUsize = AtomicUsize::new(0);
static OUTER_MESSAGE: AtomicU32 = AtomicU32::new(0);
static OUTER_SEEN: AtomicBool = AtomicBool::new(true);

/// `window::WM_WAKE`, a pass of the message loop with nothing else to do.
const WM_WAKE: u32 = 0x8062;
#[cfg(windows)]
const _: () = assert!(crate::window::WM_WAKE == WM_WAKE);

/// Posted messages and timers after which the application loop reads output
/// or presents (backend wake, diagnostic, exposure, `WM_WAKE`; the
/// synchronized-output, GPU retry, wake and progress timers).
#[must_use]
pub(crate) fn wakes(message: u32, word: usize, timers: &[usize]) -> bool {
    match message {
        0x8001 | 0x8002 | 0x8005 | WM_WAKE => true,
        0x0113 => timers.contains(&word),
        _ => false,
    }
}

/// Whether the window procedure's `message` for `window` is the delivered
/// message itself; true once, then false for any later copy.
fn outer(window: usize, message: u32) -> bool {
    !OUTER_SEEN.load(Ordering::Relaxed)
        && OUTER_WINDOW.load(Ordering::Relaxed) == window
        && OUTER_MESSAGE.load(Ordering::Relaxed) == message
        && !OUTER_SEEN.swap(true, Ordering::Relaxed)
}

#[cfg(windows)]
fn thread() -> u32 {
    // SAFETY: GetCurrentThreadId has no preconditions.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}
#[cfg(not(windows))]
fn thread() -> u32 {
    1
}

/// Run `deliver` (which dispatches `message` to `window`) with `tick`
/// available to the modal loops it may start.
pub(crate) fn with_tick(
    window: usize,
    message: u32,
    tick: &mut dyn FnMut(),
    deliver: impl FnOnce(),
) {
    let mut slot: &mut dyn FnMut() = tick;
    let previous = TICK.swap((&raw mut slot).cast(), Ordering::Relaxed);
    let previous_thread = THREAD.swap(thread(), Ordering::Relaxed);
    let saved = (
        OUTER_WINDOW.swap(window, Ordering::Relaxed),
        OUTER_MESSAGE.swap(message, Ordering::Relaxed),
        OUTER_SEEN.swap(false, Ordering::Relaxed),
    );
    deliver();
    OUTER_WINDOW.store(saved.0, Ordering::Relaxed);
    OUTER_MESSAGE.store(saved.1, Ordering::Relaxed);
    OUTER_SEEN.store(saved.2, Ordering::Relaxed);
    THREAD.store(previous_thread, Ordering::Relaxed);
    TICK.store(previous, Ordering::Relaxed);
}

/// From the window procedure, after it handled a waking `message`: a modal
/// loop dispatched it, so run the application's tick. True when it ran.
pub(crate) fn nested(window: usize, message: u32) -> bool {
    if outer(window, message) || THREAD.load(Ordering::Relaxed) != thread() {
        return false;
    }
    // Taken while it runs: a modal loop the tick itself starts stays plain.
    let tick = TICK.swap(ptr::null_mut(), Ordering::Relaxed);
    if tick.is_null() {
        return false;
    }
    // SAFETY: `with_tick` stored a pointer to its live slot and restores the
    // previous value before that frame returns; the slot is used only here,
    // on the installing thread, and not reentrantly (it is taken above).
    unsafe { (*tick.cast::<&mut dyn FnMut()>())() };
    TICK.store(tick, Ordering::Relaxed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The tick is process-wide; these tests take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_wake_inside_a_delivery_runs_the_tick_but_the_delivered_one_does_not() {
        let _turn = TURN.lock();
        let mut ran = 0;
        let mut tick = || ran += 1;
        with_tick(7, 0x0204, &mut tick, || {
            // The delivered right-click is not nested; a wake that the menu
            // loop it opened dispatches is, every time.
            assert!(!nested(7, 0x0204));
            assert!(nested(7, 0x8001));
            assert!(nested(9, 0x8001));
        });
        assert_eq!(ran, 2);
        assert!(!nested(7, 0x8001), "no tick outside a delivery");
    }

    #[test]
    fn a_delivered_wake_is_skipped_once() {
        let _turn = TURN.lock();
        let mut ran = 0;
        let mut tick = || ran += 1;
        with_tick(7, 0x8001, &mut tick, || {
            assert!(!nested(7, 0x8001));
            assert!(nested(7, 0x8001));
        });
        assert_eq!(ran, 1);
    }

    #[test]
    fn the_tick_never_reenters_itself() {
        let _turn = TURN.lock();
        let mut ran = 0;
        let mut tick = || {
            ran += 1;
            assert!(!nested(7, 0x8001));
        };
        with_tick(7, 0x0204, &mut tick, || {
            assert!(nested(7, 0x8001));
        });
        assert_eq!(ran, 1);
    }

    #[test]
    fn wakes_are_posted_wakes_and_listed_timers() {
        assert!(wakes(0x8001, 0, &[]));
        assert!(wakes(WM_WAKE, 0, &[]));
        assert!(wakes(0x0113, 2, &[2, 3]));
        assert!(!wakes(0x0113, 49, &[2, 3]));
        assert!(!wakes(0x0204, 0, &[]));
    }
}
