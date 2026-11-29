//! Crash triggers for testing the reports, compiled only with the
//! `crash-test` feature: release packages never contain them.
//!
//! `V7_CRASH_TEST=<kind>[@<point>]` crashes a process that installed crash
//! reports. Kinds: `panic`, `access-violation`, `stack-overflow`. Points:
//! `startup` (default, right after [`super::install`]) or `paint` (the first
//! `WM_PAINT` of a window, inside its window procedure).
//! `V7_CRASH_TEST_MATCH=<text>` limits it to processes whose command line
//! contains `<text>`, such as `--v7-console-agent`.
use core::sync::atomic::{AtomicU8, Ordering::SeqCst};

const PANIC: u8 = 1;
const ACCESS_VIOLATION: u8 = 2;
const STACK_OVERFLOW: u8 = 3;
/// The kind armed for the first paint.
static PAINT: AtomicU8 = AtomicU8::new(0);

pub(super) fn startup() {
    let mut value = [0_u16; 64];
    let Some(value) = variable(windows_sys::core::w!("V7_CRASH_TEST"), &mut value) else {
        return;
    };
    let mut wanted = [0_u16; 256];
    if let Some(wanted) = variable(windows_sys::core::w!("V7_CRASH_TEST_MATCH"), &mut wanted)
        && !super::command_line()
            .windows(wanted.len())
            .any(|part| part == wanted)
    {
        return;
    }
    let (kind, point) = match value.iter().position(|u| *u == u16::from(b'@')) {
        Some(at) => (
            value.get(..at).unwrap_or_default(),
            value.get(at + 1..).unwrap_or_default(),
        ),
        None => (value, &[][..]),
    };
    let kind = if equal(kind, "panic") {
        PANIC
    } else if equal(kind, "access-violation") {
        ACCESS_VIOLATION
    } else if equal(kind, "stack-overflow") {
        STACK_OVERFLOW
    } else {
        return;
    };
    // No Windows Error Reporting dialog for a test crash on a shared desktop.
    // SAFETY: Changes only this process's (and its children's) error mode.
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::{SEM_NOGPFAULTERRORBOX, SetErrorMode};
        SetErrorMode(SEM_NOGPFAULTERRORBOX);
    }
    if equal(point, "paint") {
        PAINT.store(kind, SeqCst);
    } else if point.is_empty() || equal(point, "startup") {
        fire(kind);
    }
}

/// Called on each `WM_PAINT`.
pub fn paint() {
    let kind = PAINT.swap(0, SeqCst);
    if kind != 0 {
        fire(kind);
    }
}

/// The report's own `+version --full` process must not crash too.
pub(super) fn disarm() {
    // SAFETY: NUL-terminated name; null removes the variable.
    unsafe {
        windows_sys::Win32::System::Environment::SetEnvironmentVariableW(
            windows_sys::core::w!("V7_CRASH_TEST"),
            core::ptr::null(),
        );
    }
}

#[allow(clippy::panic)] // The point of this module.
fn fire(kind: u8) {
    match kind {
        PANIC => panic!("V7_CRASH_TEST panic"),
        ACCESS_VIOLATION => {
            let address: *mut u32 = core::ptr::with_exposed_provenance_mut(16);
            // SAFETY: Not safe at all: this write faults on purpose.
            unsafe { address.write_volatile(0x7777) };
        }
        STACK_OVERFLOW => overflow(),
        _ => {}
    }
}

/// A frame larger than the 16 MiB main stack voyager7.exe reserves: its
/// stack probe faults.
#[inline(never)]
#[allow(clippy::large_stack_arrays)] // The point: it is too large.
fn overflow() {
    let mut frame = [0_u8; 64 << 20];
    core::hint::black_box(&mut frame);
}

fn variable(name: windows_sys::core::PCWSTR, buffer: &mut [u16]) -> Option<&[u16]> {
    // SAFETY: NUL-terminated name; the length bounds the write.
    let length = unsafe {
        windows_sys::Win32::System::Environment::GetEnvironmentVariableW(
            name,
            buffer.as_mut_ptr(),
            u32::try_from(buffer.len()).unwrap_or(0),
        )
    } as usize;
    buffer
        .get(..length)
        .filter(|v| !v.is_empty() && length < buffer.len())
}

fn equal(units: &[u16], text: &str) -> bool {
    units.iter().copied().eq(text.encode_utf16())
}
