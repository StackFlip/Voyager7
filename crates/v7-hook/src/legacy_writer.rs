//! Native ASCII output spends bounded row credit before conhost can overwrite unseen rows.
use crate::runtime::{Handle, Runtime};
use core::ffi::c_void;
use v7_hook::{
    legacy::{Ledger, Plan},
    perf,
    protocol::{Kind, Notice},
    transport::{Endpoint, Error},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    Storage::FileSystem::WriteFile,
    System::Console::{WriteConsoleA, WriteConsoleW},
};
#[derive(Clone, Copy)]
struct Encoding<T> {
    route: fn(&Ledger, &[T], bool) -> (Plan, Ledger),
    vt: fn(&mut Endpoint, u64, &[T]) -> (usize, bool),
    utf8_bytes: fn(&[T]) -> bool,
    commit: fn(&mut Ledger, &[T]) -> bool,
    feeds: fn(&[T]) -> u32,
    /// Replayable units are ASCII in either encoding.
    narrow: fn(T) -> u8,
    widen: fn(T) -> u16,
}
struct Accepted {
    count: usize,
    requested: usize,
    result: i32,
    error: u32,
}
enum Step {
    Acquire,
    Accepted(Accepted),
}
fn eligible(runtime: &Runtime, entry: Option<Handle>) -> Option<Handle> {
    entry.filter(|entry| {
        runtime.active
            && entry.writable()
            && entry.buffer != 0
            && runtime
                .endpoint
                .as_ref()
                .is_some_and(Endpoint::legacy_credit)
    })
}
pub unsafe fn wide(
    runtime: &mut Runtime,
    entry: Option<Handle>,
    text: *const c_void,
    count: u32,
    out: *mut u32,
    reserved: *const c_void,
) -> Option<i32> {
    if text.is_null() || count == 0 || !reserved.is_null() {
        return None;
    }
    let entry = eligible(runtime, entry)?;
    let handle = entry.value as HANDLE;
    // SAFETY: A console write caller provides count readable UTF-16 units; the bounded scanner never exceeds them.
    unsafe {
        let source = core::slice::from_raw_parts(text.cast::<u16>(), count as usize);
        let encoding = Encoding {
            route: Ledger::route_wide,
            vt: |endpoint, buffer, source| crate::writer::stream_wide(endpoint, buffer, source, 3),
            utf8_bytes: |_| false,
            commit: Ledger::accepted_wide,
            feeds: |source| {
                source
                    .iter()
                    .fold(0, |count, &unit| count + u32::from(unit == 10))
            },
            narrow: |unit| unit.to_le_bytes()[0],
            widen: |unit| unit,
        };
        Some(run(
            runtime,
            entry.buffer,
            source,
            out,
            encoding,
            |source, count, accepted| {
                WriteConsoleW(handle, source.cast(), count, accepted, reserved)
            },
        ))
    }
}
pub unsafe fn bytes(
    runtime: &mut Runtime,
    entry: Option<Handle>,
    text: *const u8,
    count: u32,
    out: *mut u32,
    reserved: *mut c_void,
    file: bool,
) -> Option<i32> {
    if text.is_null() || count == 0 || !reserved.is_null() || (file && out.is_null()) {
        return None;
    }
    let entry = eligible(runtime, entry)?;
    let handle = entry.value as HANDLE;
    // SAFETY: Synchronous console writes provide count readable bytes; asynchronous/file handles remain native.
    unsafe {
        let source = core::slice::from_raw_parts(text, count as usize);
        let encoding = Encoding {
            route: Ledger::route,
            vt: crate::writer::stream_bytes,
            utf8_bytes: |source| {
                !source.is_ascii()
                    && windows_sys::Win32::System::Console::GetConsoleOutputCP() == 65001
            },
            commit: Ledger::accepted,
            feeds: |source| {
                source
                    .iter()
                    .fold(0, |count, &byte| count + u32::from(byte == 10))
            },
            narrow: |byte| byte,
            widen: u16::from,
        };
        Some(run(
            runtime,
            entry.buffer,
            source,
            out,
            encoding,
            |source, count, accepted| {
                if file {
                    WriteFile(handle, source, count, accepted, reserved.cast())
                } else {
                    WriteConsoleA(handle, source, count, accepted, reserved)
                }
            },
        ))
    }
}
#[allow(clippy::too_many_lines)] // Keep native error handling and opt-in stage measurements in one transaction.
fn run<T: Copy>(
    runtime: &mut Runtime,
    buffer: u64,
    source: &[T],
    out: *mut u32,
    encoding: Encoding<T>,
    mut native: impl FnMut(*const T, u32, *mut u32) -> i32,
) -> i32 {
    let Some(endpoint) = runtime.endpoint.as_mut() else {
        return 0;
    };
    let started = perf::ticks();
    endpoint.profile_add(perf::LEGACY_CALLS, 1);
    let implicit_vt = endpoint.implicit_vt();
    let mut offset = 0;
    let mut short = false;
    // SAFETY: Capture native success's incoming LastError before our synchronization calls.
    let mut outcome = (1, unsafe { GetLastError() });
    for _ in 0..source.len().saturating_mul(2).saturating_add(64) {
        if offset == source.len() {
            break;
        }
        endpoint.profile_add(perf::CALL_ITERATIONS, 1);
        let remaining = source.get(offset..).unwrap_or_default();
        let result = endpoint.legacy_call(buffer, |endpoint, ledger| {
            step(
                endpoint,
                ledger,
                (buffer, implicit_vt),
                remaining,
                encoding,
                outcome.1,
                &mut native,
            )
        });
        match result {
            Ok(Step::Acquire) => {}
            Ok(Step::Accepted(accepted)) => {
                offset += accepted.count;
                outcome = (accepted.result, accepted.error);
                if accepted.result == 0 || accepted.count < accepted.requested {
                    short = true;
                    break;
                }
            }
            Err(error) => {
                outcome = (0, failure(error));
                break;
            }
        }
    }
    if offset < source.len() && !short && outcome.0 != 0 {
        outcome = (0, 1460);
    }
    assert!(offset <= source.len());
    endpoint.profile_add(perf::LEGACY_TICKS, perf::ticks().saturating_sub(started));
    // SAFETY: This is the original optional accepted-count output; only the successfully native-written prefix is acknowledged.
    unsafe {
        if !out.is_null() {
            *out = u32::try_from(offset).unwrap_or(u32::MAX);
        }
        SetLastError(outcome.1);
    }
    outcome.0
}
#[allow(clippy::too_many_lines)] // The measured native transaction preserves exact accepted-prefix/error ordering.
fn step<T: Copy>(
    endpoint: &mut Endpoint,
    ledger: &mut Ledger,
    context: (u64, bool),
    source: &[T],
    encoding: Encoding<T>,
    incoming: u32,
    native: &mut impl FnMut(*const T, u32, *mut u32) -> i32,
) -> Result<Step, Error> {
    let (buffer, implicit_vt) = context;
    // A different process can transfer ownership while we wait for the lock.
    if implicit_vt && endpoint.output_vt(buffer) == Some(true) {
        return Ok(vt_write(endpoint, buffer, source, encoding.vt, incoming));
    }
    if !ledger.initialized() {
        endpoint.profile_add(perf::UNINITIALIZED, 1);
        endpoint.request_legacy(buffer)?;
        return Ok(Step::Acquire);
    }
    let plan_start = perf::ticks();
    let (plan, predicted) = (encoding.route)(ledger, source, implicit_vt);
    // Win7 conhost mangles multibyte UTF-8 writes. Send them as a stream before
    // conhost sees the bytes, even if the payload has no escape introducer.
    let plan = if implicit_vt && plan == Plan::Untrusted && (encoding.utf8_bytes)(source) {
        Plan::Vt
    } else {
        plan
    };
    let (requested, trusted, stream) = match plan {
        Plan::Vt => {
            endpoint.begin_implicit_vt(buffer)?;
            ledger.invalidate();
            return Ok(vt_write(endpoint, buffer, source, encoding.vt, incoming));
        }
        Plan::Acquire => {
            endpoint.profile_add(perf::CREDIT_EXHAUSTED, 1);
            endpoint.request_legacy(buffer)?;
            return Ok(Step::Acquire);
        }
        // A full ring is drained by the same acquisition that renews credit.
        Plan::Stream(length) if endpoint.text_free() < length => {
            endpoint.profile_add(perf::CREDIT_EXHAUSTED, 1);
            endpoint.request_legacy(buffer)?;
            return Ok(Step::Acquire);
        }
        Plan::Stream(length) => (length, true, true),
        Plan::Credit(length) => (length, true, false),
        Plan::Untrusted => {
            endpoint.profile_add(perf::UNTRUSTED, 1);
            (source.len(), false, false)
        }
    };
    endpoint.profile_add(perf::PLAN_TICKS, perf::ticks().saturating_sub(plan_start));
    let native_start = perf::ticks();
    let mut count = 0;
    // SAFETY: Restore the API caller's error state immediately before the native operation.
    unsafe {
        SetLastError(incoming);
    }
    let result = native(
        source.as_ptr(),
        u32::try_from(requested).map_err(|_| Error::OperatingSystem(87))?,
        &raw mut count,
    );
    // SAFETY: GetLastError is thread-local and read immediately after the original native API.
    let mut accepted = Accepted {
        count: usize::try_from(count).map_err(|_| Error::OperatingSystem(13))?,
        requested,
        result,
        error: unsafe { GetLastError() },
    };
    endpoint.profile_add(
        perf::NATIVE_TICKS,
        perf::ticks().saturating_sub(native_start),
    );
    endpoint.profile_add(perf::NATIVE_CALLS, 1);
    endpoint.profile_add(perf::NATIVE_UNITS, accepted.count as u64);
    let commit_start = perf::ticks();
    if accepted.count > requested {
        return Err(Error::OperatingSystem(13));
    }
    let prefix = source
        .get(..accepted.count)
        .ok_or(Error::OperatingSystem(13))?;
    if trusted {
        if accepted.count == requested {
            *ledger = predicted;
        } else if !if stream {
            ledger.streamed_units(prefix.iter().map(|unit| (encoding.widen)(*unit)))
        } else {
            (encoding.commit)(ledger, prefix)
        } {
            accepted.result = 0;
            accepted.error = 13;
        }
    } else {
        ledger.invalidate();
        if let Err(error) = endpoint.request_legacy(buffer) {
            accepted.result = 0;
            accepted.error = failure(error);
        }
    }
    endpoint.profile_add(
        perf::COMMIT_TICKS,
        perf::ticks().saturating_sub(commit_start),
    );
    let notify_start = perf::ticks();
    if stream && accepted.count != 0 {
        // SAFETY: legacy_call holds the call lock for this whole step: one producer.
        if let Err(error) = unsafe { endpoint.publish_text(prefix, encoding.narrow) } {
            accepted.result = 0;
            accepted.error = failure(error);
        }
    } else if accepted.count != 0 {
        let notice = Notice {
            buffer,
            kind: Kind::LineFeeds,
            line_feeds: (encoding.feeds)(prefix),
            // SAFETY: The producer process is live during this native call.
            process: unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() },
        };
        if let Err(error) = endpoint.notify_notice(notice) {
            accepted.result = 0;
            accepted.error = failure(error);
        }
    }
    endpoint.profile_add(
        perf::NOTIFY_TICKS,
        perf::ticks().saturating_sub(notify_start),
    );
    Ok(Step::Accepted(accepted))
}
fn failure(error: Error) -> u32 {
    match error {
        Error::OperatingSystem(code) => code,
        Error::Timeout => 1460,
        _ => 109,
    }
}

fn vt_write<T>(
    endpoint: &mut Endpoint,
    buffer: u64,
    source: &[T],
    stream: fn(&mut Endpoint, u64, &[T]) -> (usize, bool),
    incoming: u32,
) -> Step {
    let (count, complete) = stream(endpoint, buffer, source);
    Step::Accepted(Accepted {
        count,
        requested: source.len(),
        result: i32::from(complete),
        error: if complete { incoming } else { 109 },
    })
}
