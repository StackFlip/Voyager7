//! Console-mode virtualization and bounded, allocation-free VT conversion.
use crate::runtime::{self, Runtime};
use core::ffi::c_void;
use v7_hook::protocol::{Kind, Record};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    Globalization::{IsDBCSLeadByteEx, MultiByteToWideChar},
    Storage::FileSystem::WriteFile,
    System::{
        Console::{
            GetConsoleMode, GetConsoleOutputCP, SetConsoleMode, WriteConsoleA, WriteConsoleW,
        },
        IO::OVERLAPPED,
    },
};

pub unsafe extern "system" fn set_mode(handle: HANDLE, requested: u32) -> i32 {
    // SAFETY: The native API validates the handle. Only known output handles virtualize VT bits.
    unsafe {
        runtime::access(|runtime| {
            let entry = runtime.handle(handle);
            let output = entry.is_some_and(|entry| entry.output() && entry.buffer != 0)
                && runtime.endpoint.is_some()
                && runtime.active;
            // Scrape-only leaves the VT bit to conhost, which rejects it on Win7.
            let virtual_vt = output
                && requested & 4 != 0
                && !runtime
                    .endpoint
                    .as_ref()
                    .is_some_and(v7_hook::transport::Endpoint::scrape_only);
            if output
                && runtime
                    .endpoint
                    .as_ref()
                    .is_some_and(v7_hook::transport::Endpoint::integrated)
                && entry.is_some_and(|entry| {
                    entry.vt
                        || virtual_vt
                        || runtime
                            .endpoint
                            .as_ref()
                            .is_some_and(v7_hook::transport::Endpoint::legacy_credit)
                })
            {
                return transition(runtime, handle, requested, virtual_vt);
            }
            let native = if virtual_vt {
                requested & !0x000c
            } else {
                requested
            };
            let result = SetConsoleMode(handle, native);
            let error = GetLastError();
            if result != 0
                && runtime.active
                && entry.is_some_and(|entry| entry.output() && entry.buffer != 0)
            {
                runtime.mode(handle, virtual_vt, requested & 8 != 0);
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| SetConsoleMode(handle, requested))
    }
}
fn transition(runtime: &mut Runtime, handle: HANDLE, requested: u32, virtual_vt: bool) -> i32 {
    let entry = runtime.handle(handle);
    let buffer = entry.map_or(0, |entry| entry.buffer);

    let Some(mut endpoint) = runtime.endpoint.take() else {
        // SAFETY: LastError is thread-local.
        unsafe {
            SetLastError(109);
        }
        return 0;
    };
    let outcome = endpoint.control_call(buffer, |endpoint| {
        // SAFETY: The caller supplies a console-mode handle; native validation is unchanged.
        unsafe {
            let native = if virtual_vt {
                requested & !0x000c
            } else {
                requested
            };
            let result = SetConsoleMode(handle, native);
            let saved = GetLastError();
            if result == 0 {
                return Ok((result, saved));
            }
            let was_vt = endpoint.output_vt(buffer) == Some(true);
            if !endpoint.set_output_mode(buffer, virtual_vt, requested & 8 != 0) {
                return Err(v7_hook::transport::Error::OperatingSystem(13));
            }
            runtime.mode(handle, virtual_vt, requested & 8 != 0);
            let mut info: windows_sys::Win32::System::Console::CONSOLE_SCREEN_BUFFER_INFO =
                core::mem::zeroed();
            if windows_sys::Win32::System::Console::GetConsoleScreenBufferInfo(
                handle,
                &raw mut info,
            ) == 0
            {
                return Err(v7_hook::transport::Error::OperatingSystem(GetLastError()));
            }
            if was_vt || virtual_vt {
                let effective = requested
                    | if endpoint.implicit_active(buffer) {
                        4
                    } else {
                        0
                    };
                endpoint.mode_applied(buffer, effective, info.wAttributes)?;
            } else {
                endpoint.notify_notice(v7_hook::protocol::Notice {
                    buffer,
                    process: windows_sys::Win32::System::Threading::GetCurrentProcessId(),
                    kind: Kind::Dirty,
                    line_feeds: 0,
                })?;
            }
            Ok((result, saved))
        }
    });
    runtime.endpoint = Some(endpoint);
    let (result, error) = match outcome {
        Ok(value) => value,
        Err(v7_hook::transport::Error::OperatingSystem(code)) => (0, code),
        Err(v7_hook::transport::Error::Timeout) => (0, 1460),
        _ => (0, 109),
    };
    // SAFETY: Preserve native success/errors, or return an explicit transition failure.
    unsafe {
        SetLastError(error);
    }
    result
}
pub unsafe extern "system" fn get_mode(handle: HANDLE, mode: *mut u32) -> i32 {
    // SAFETY: Native mode query validates the caller's output pointer before virtual bits are added.
    unsafe {
        runtime::access(|runtime| {
            let result = GetConsoleMode(handle, mode);
            if result != 0
                && !mode.is_null()
                && runtime.active
                && let Some(entry) = runtime.handle(handle).filter(|entry| entry.output())
                && runtime.requested_vt(entry)
            {
                *mode |= 4;
                if runtime
                    .endpoint
                    .as_ref()
                    .is_some_and(|e| e.no_return(entry.buffer))
                {
                    *mode |= 8;
                }
            }
            result
        })
        .unwrap_or_else(|| GetConsoleMode(handle, mode))
    }
}
pub unsafe extern "system" fn wide(
    handle: HANDLE,
    text: *const c_void,
    count: u32,
    out: *mut u32,
    reserved: *const c_void,
) -> i32 {
    // SAFETY: Caller supplies the WriteConsoleW argument contract; the native fallback is unchanged.
    unsafe {
        runtime::access(|runtime| {
            let entry = runtime.handle(handle);
            if !text.is_null()
                && let Some(output) = entry.filter(|entry| entry.writable() && entry.vt)
                && runtime.active
                && reserved.is_null()
            {
                let incoming = GetLastError();
                let source = core::slice::from_raw_parts(text.cast::<u16>(), count as usize);
                if let Some((accepted, complete)) = send(
                    runtime,
                    output.buffer,
                    source,
                    |endpoint, buffer, source| stream_wide(endpoint, buffer, source, 3),
                ) {
                    if !out.is_null() {
                        *out = u32::try_from(accepted).unwrap_or(0);
                    }
                    SetLastError(if complete { incoming } else { 109 });
                    return i32::from(complete);
                }
            }
            if let Some(result) =
                crate::legacy_writer::wide(runtime, entry, text, count, out, reserved)
            {
                return result;
            }
            release_unknown(runtime, entry);
            let mut accepted = 0;
            let destination = if out.is_null() {
                &raw mut accepted
            } else {
                out
            };
            let result = WriteConsoleW(handle, text.cast(), count, destination, reserved);
            let error = GetLastError();
            if result != 0 && !text.is_null() {
                let source = core::slice::from_raw_parts(
                    text.cast::<u16>(),
                    (*destination).min(count) as usize,
                );
                runtime.notice(
                    Kind::LineFeeds,
                    handle,
                    v7_hook::text::wide_line_feeds(source, count),
                );
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| WriteConsoleW(handle, text.cast(), count, out, reserved))
    }
}
/// A console output handle the hook never saw open has no buffer identity: on
/// Win7, mode.com's ulib stream reaches the hook that way. Its write lands
/// natively in the active buffer.
fn release_unknown(runtime: &mut Runtime, entry: Option<crate::runtime::Handle>) {
    if entry.is_some_and(|entry| entry.buffer == 0) {
        release_implicit(runtime, entry);
    }
}
/// A native write lands in conhost, which the scraper does not read while a VT
/// stream owns that buffer. Hand the buffer back to native first, as for an
/// unhooked child, so the scraper captures the write instead of the hidden
/// console swallowing it.
pub(crate) fn release_implicit(runtime: &mut Runtime, entry: Option<crate::runtime::Handle>) {
    let Some(entry) = entry.filter(|entry| entry.output()) else {
        return;
    };
    if !runtime.active {
        return;
    }
    if let Some(endpoint) = runtime.endpoint.as_mut()
        && let Some(buffer) = v7_hook::device::native_target(entry.buffer, endpoint.active_buffer())
    {
        let release = match endpoint.native_cells(buffer) {
            v7_hook::modes::Handoff::Keep => false,
            v7_hook::modes::Handoff::Implicit => true,
            // Requested VT (Vim 9 asks for it, then draws native cells): lend the
            // shown buffer to native output. Cells in a hidden buffer show nowhere.
            v7_hook::modes::Handoff::Lend => endpoint.active_buffer() == Some(buffer),
        };
        if release {
            let _ = endpoint.restore_native_output(buffer, 0);
        }
    }
}
fn send<T>(
    runtime: &mut Runtime,
    buffer: u64,
    source: &[T],
    stream: impl FnOnce(&mut v7_hook::transport::Endpoint, u64, &[T]) -> (usize, bool),
) -> Option<(usize, bool)> {
    let result = runtime
        .endpoint
        .as_mut()
        .map_or(Some((0, false)), |endpoint| {
            endpoint
                .serialize_call(|endpoint| {
                    // An unhooked child may have forced a native handoff while we waited.
                    if endpoint.implicit_vt() && endpoint.output_vt(buffer) == Some(false) {
                        return Ok(None);
                    }
                    Ok(Some(stream(endpoint, buffer, source)))
                })
                .unwrap_or(Some((0, false)))
        });
    if result.is_some_and(|(_, complete)| !complete) {
        runtime.disconnect();
    }
    result
}
pub(super) fn stream_wide(
    endpoint: &mut v7_hook::transport::Endpoint,
    buffer: u64,
    source: &[u16],
    boundaries: u32,
) -> (usize, bool) {
    let mut consumed = 0;
    for _ in 0..source.len().saturating_add(1) {
        let Some(remaining) = source.get(consumed..) else {
            return (consumed, false);
        };
        if remaining.is_empty() {
            return (consumed, true);
        }
        let mut record = Record::empty(Kind::Vt);
        let (units, bytes) = v7_hook::text::utf16_chunk(remaining, &mut record.data);
        if units == 0 {
            return (consumed, false);
        }
        record.buffer = buffer;
        record.process = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
        record.length = u32::try_from(bytes).unwrap_or(0);
        record.boundaries = if consumed == 0 { boundaries & 1 } else { 0 };
        if consumed + units == source.len() {
            record.boundaries |= boundaries & 2;
        }
        if endpoint.send(record).is_err() {
            return (consumed, false);
        }
        consumed += units;
    }
    (consumed, false)
}
pub unsafe extern "system" fn narrow(
    handle: HANDLE,
    text: *const u8,
    count: u32,
    out: *mut u32,
    reserved: *const c_void,
) -> i32 {
    // SAFETY: These are the original WriteConsoleA arguments; native fallback validates them.
    unsafe { byte_write(handle, text, count, out, reserved.cast_mut(), false) }
}
pub unsafe extern "system" fn file(
    handle: HANDLE,
    text: *const u8,
    count: u32,
    out: *mut u32,
    overlapped: *mut OVERLAPPED,
) -> i32 {
    // SAFETY: The native fallback preserves asynchronous/file semantics unchanged.
    unsafe { byte_write(handle, text, count, out, overlapped.cast(), true) }
}
unsafe fn byte_write(
    handle: HANDLE,
    text: *const u8,
    count: u32,
    out: *mut u32,
    reserved: *mut c_void,
    file: bool,
) -> i32 {
    // SAFETY: Accepted prefixes are examined only after a successful synchronous console write.
    unsafe {
        runtime::access(|runtime| {
            let entry = runtime.handle(handle);
            let output = entry.is_some_and(crate::runtime::Handle::output);
            let synchronous = v7_hook::device::takes_over_byte_write(!reserved.is_null());
            if output
                && synchronous
                && !text.is_null()
                && let Some(target) = entry.filter(|entry| entry.writable() && entry.vt)
                && runtime.active
            {
                let incoming = GetLastError();
                let source = core::slice::from_raw_parts(text, count as usize);
                if let Some((accepted, complete)) =
                    send(runtime, target.buffer, source, stream_bytes)
                {
                    if !out.is_null() {
                        *out = u32::try_from(accepted).unwrap_or(0);
                    }
                    SetLastError(if complete { incoming } else { 109 });
                    return i32::from(complete);
                }
            }
            if let Some(result) =
                crate::legacy_writer::bytes(runtime, entry, text, count, out, reserved, file)
            {
                return result;
            }
            release_unknown(runtime, entry);
            let mut accepted = 0;
            // A synchronous console write may omit its count (Win32-OpenSSH does);
            // count it here so its line feeds are still reported.
            let destination = if out.is_null() && (!file || (output && synchronous)) {
                &raw mut accepted
            } else {
                out
            };
            let result = if file {
                WriteFile(handle, text, count, destination, reserved.cast())
            } else {
                WriteConsoleA(handle, text, count, destination, reserved)
            };
            let error = GetLastError();
            if result != 0 && output && synchronous && !text.is_null() && !destination.is_null() {
                let source = core::slice::from_raw_parts(text, (*destination).min(count) as usize);
                runtime.notice(
                    Kind::LineFeeds,
                    handle,
                    source
                        .iter()
                        .fold(0_u32, |count, byte| count + u32::from(*byte == 10)),
                );
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| {
            if file {
                WriteFile(handle, text, count, out, reserved.cast())
            } else {
                WriteConsoleA(handle, text, count, out, reserved)
            }
        })
    }
}
pub(super) fn stream_bytes(
    endpoint: &mut v7_hook::transport::Endpoint,
    buffer: u64,
    source: &[u8],
) -> (usize, bool) {
    // SAFETY: The output code page is process-console state and needs no arguments.
    let code_page = unsafe { GetConsoleOutputCP() };
    if code_page == 65001 {
        return stream_utf8(endpoint, buffer, source);
    }
    let mut consumed = 0;
    for _ in 0..source.len().saturating_add(1) {
        let Some(remaining) = source.get(consumed..) else {
            return (consumed, false);
        };
        if remaining.is_empty() {
            return (consumed, true);
        }
        let length = byte_chunk(remaining, code_page);
        if length == 0 {
            return (consumed, false);
        }
        let mut wide = [0; 2048];
        // SAFETY: Both buffers have the stated bounds; the code page was obtained from conhost.
        let units = unsafe {
            MultiByteToWideChar(
                code_page,
                0,
                remaining.as_ptr(),
                i32::try_from(length).unwrap_or(0),
                wide.as_mut_ptr(),
                2048,
            )
        };
        let Ok(units) = usize::try_from(units) else {
            return (consumed, false);
        };
        if units == 0 {
            return (consumed, false);
        }
        let Some(text) = wide.get(..units) else {
            return (consumed, false);
        };
        let flags = u32::from(consumed == 0)
            | if consumed + length == source.len() {
                2
            } else {
                0
            };
        if !stream_wide(endpoint, buffer, text, flags).1 {
            return (consumed, false);
        }
        consumed += length;
    }
    (consumed, false)
}
fn stream_utf8(
    endpoint: &mut v7_hook::transport::Endpoint,
    buffer: u64,
    source: &[u8],
) -> (usize, bool) {
    let mut consumed = 0;
    // SAFETY: The producer is live throughout this write.
    let process = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
    for bytes in source.chunks(v7_hook::protocol::PAYLOAD_BYTES) {
        let mut record = Record::empty(Kind::Vt);
        record.buffer = buffer;
        record.process = process;
        record.length = u32::try_from(bytes.len()).unwrap_or(0);
        record.boundaries = u32::from(consumed == 0)
            | if consumed + bytes.len() == source.len() {
                2
            } else {
                0
            };
        let Some(payload) = record.data.get_mut(..bytes.len()) else {
            return (consumed, false);
        };
        payload.copy_from_slice(bytes);
        if endpoint.send(record).is_err() {
            return (consumed, false);
        }
        consumed += bytes.len();
    }
    (consumed, true)
}

fn byte_chunk(source: &[u8], code_page: u32) -> usize {
    let limit = source.len().min(1024);
    if source.get(..limit).is_some_and(<[u8]>::is_ascii) {
        return limit;
    }
    let mut consumed = 0;
    while consumed < limit {
        let Some(&byte) = source.get(consumed) else {
            break;
        };
        // SAFETY: IsDBCSLeadByteEx accepts arbitrary byte values and a valid console code page.
        let length = if unsafe { IsDBCSLeadByteEx(code_page, byte) } != 0 {
            2
        } else {
            1
        };
        if consumed + length > limit {
            if limit == source.len() {
                consumed = limit;
            }
            break;
        }
        consumed += length;
    }
    consumed
}
