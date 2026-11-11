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
    // SAFETY: The native API validates the handle. Only validated output handles virtualize bit 4.
    unsafe {
        runtime::access(|runtime| {
            let known = runtime
                .handle(handle)
                .is_some_and(|entry| entry.output() && entry.buffer != 0);
            let output = known && runtime.endpoint.is_some() && runtime.active;
            let result = SetConsoleMode(handle, if output { requested & !4 } else { requested });
            let error = GetLastError();
            if result != 0 && known {
                runtime.mode(handle, output && requested & 4 != 0);
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| SetConsoleMode(handle, requested))
    }
}
pub unsafe extern "system" fn get_mode(handle: HANDLE, mode: *mut u32) -> i32 {
    // SAFETY: Native mode query validates the caller's output pointer before virtual bits are added.
    unsafe {
        runtime::access(|runtime| {
            let result = GetConsoleMode(handle, mode);
            if result != 0
                && !mode.is_null()
                && runtime
                    .handle(handle)
                    .is_some_and(|entry| entry.output() && entry.vt)
                && runtime.active
            {
                *mode |= 4;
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
            if !text.is_null()
                && runtime
                    .handle(handle)
                    .is_some_and(|entry| entry.output() && entry.writable() && entry.vt)
                && runtime.active
                && reserved.is_null()
            {
                let incoming = GetLastError();
                let source = core::slice::from_raw_parts(text.cast::<u16>(), count as usize);
                let (accepted, complete) = send_wide(runtime, handle, source, 3);
                if !out.is_null() {
                    *out = u32::try_from(accepted).unwrap_or(0);
                }
                if !complete {
                    SetLastError(109);
                    return 0;
                }
                SetLastError(incoming);
                return 1;
            }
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
fn send_wide(
    runtime: &mut Runtime,
    handle: HANDLE,
    source: &[u16],
    boundaries: u32,
) -> (usize, bool) {
    let buffer = runtime
        .handle(handle)
        .map_or(handle as u64, |entry| entry.buffer);
    let result = runtime.endpoint.as_mut().map_or((0, false), |endpoint| {
        endpoint
            .serialize_call(|endpoint| Ok(stream_wide(endpoint, buffer, source, boundaries)))
            .unwrap_or((0, false))
    });
    if !result.1 {
        runtime.disconnect();
    }
    result
}
fn stream_wide(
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
            let output = runtime
                .handle(handle)
                .is_some_and(crate::runtime::Handle::output);
            if output
                && reserved.is_null()
                && !text.is_null()
                && (!file || !out.is_null())
                && runtime
                    .handle(handle)
                    .is_some_and(|entry| entry.writable() && entry.vt)
                && runtime.active
            {
                let incoming = GetLastError();
                let source = core::slice::from_raw_parts(text, count as usize);
                let (accepted, complete) = send_bytes(runtime, handle, source);
                if !out.is_null() {
                    *out = u32::try_from(accepted).unwrap_or(0);
                }
                if !complete {
                    SetLastError(109);
                    return 0;
                }
                SetLastError(incoming);
                return 1;
            }
            let mut accepted = 0;
            let destination = if !file && out.is_null() {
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
            if result != 0
                && output
                && reserved.is_null()
                && !text.is_null()
                && !destination.is_null()
            {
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
fn send_bytes(runtime: &mut Runtime, handle: HANDLE, source: &[u8]) -> (usize, bool) {
    let buffer = runtime
        .handle(handle)
        .map_or(handle as u64, |entry| entry.buffer);
    let result = runtime.endpoint.as_mut().map_or((0, false), |endpoint| {
        endpoint
            .serialize_call(|endpoint| Ok(stream_bytes(endpoint, buffer, source)))
            .unwrap_or((0, false))
    });
    if !result.1 {
        runtime.disconnect();
    }
    result
}
fn stream_bytes(
    endpoint: &mut v7_hook::transport::Endpoint,
    buffer: u64,
    source: &[u8],
) -> (usize, bool) {
    // SAFETY: The output code page is process-console state and needs no arguments.
    let code_page = unsafe { GetConsoleOutputCP() };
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
fn byte_chunk(source: &[u8], code_page: u32) -> usize {
    let limit = source.len().min(1024);
    let mut consumed = 0;
    while consumed < limit {
        let Some(&byte) = source.get(consumed) else {
            break;
        };
        let length = if code_page == 65001 {
            match byte {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => 1,
            }
        } else {
            // SAFETY: IsDBCSLeadByteEx accepts arbitrary byte values and a valid console code page.
            if unsafe { IsDBCSLeadByteEx(code_page, byte) } != 0 {
                2
            } else {
                1
            }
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
