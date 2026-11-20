//! Native cell writers never reach a VT stream, and native cell readers never see
//! one: hand their buffer to native output first.
use crate::runtime;
use windows_sys::Win32::{
    Foundation::HANDLE,
    System::Console::{
        CHAR_INFO, COORD, ReadConsoleOutputA, ReadConsoleOutputAttribute,
        ReadConsoleOutputCharacterA, ReadConsoleOutputCharacterW, ReadConsoleOutputW, SMALL_RECT,
        WriteConsoleOutputA, WriteConsoleOutputAttribute, WriteConsoleOutputCharacterA,
        WriteConsoleOutputCharacterW, WriteConsoleOutputW,
    },
};
/// Replacements for `v7_hook::device::{writes_native_cells, reads_native_cells}`.
pub(crate) fn replacement(name: &[u8]) -> usize {
    match name {
        b"WriteConsoleOutputW" => output_wide as *const () as usize,
        b"WriteConsoleOutputA" => output_narrow as *const () as usize,
        b"WriteConsoleOutputCharacterW" => characters_wide as *const () as usize,
        b"WriteConsoleOutputCharacterA" => characters_narrow as *const () as usize,
        b"WriteConsoleOutputAttribute" => attributes as *const () as usize,
        b"ReadConsoleOutputW" => read_wide as *const () as usize,
        b"ReadConsoleOutputA" => read_narrow as *const () as usize,
        b"ReadConsoleOutputCharacterW" => read_characters_wide as *const () as usize,
        b"ReadConsoleOutputCharacterA" => read_characters_narrow as *const () as usize,
        b"ReadConsoleOutputAttribute" => read_attributes as *const () as usize,
        _ => 0,
    }
}
fn native(handle: HANDLE, write: impl Fn() -> i32) -> i32 {
    runtime::access(|runtime| {
        let entry = runtime.handle(handle);
        crate::writer::release_implicit(runtime, entry);
        write()
    })
    .unwrap_or_else(&write)
}
unsafe extern "system" fn output_wide(
    handle: HANDLE,
    cells: *const CHAR_INFO,
    size: COORD,
    origin: COORD,
    region: *mut SMALL_RECT,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        WriteConsoleOutputW(handle, cells, size, origin, region)
    })
}
unsafe extern "system" fn output_narrow(
    handle: HANDLE,
    cells: *const CHAR_INFO,
    size: COORD,
    origin: COORD,
    region: *mut SMALL_RECT,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        WriteConsoleOutputA(handle, cells, size, origin, region)
    })
}
unsafe extern "system" fn characters_wide(
    handle: HANDLE,
    text: *const u16,
    count: u32,
    origin: COORD,
    written: *mut u32,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        WriteConsoleOutputCharacterW(handle, text, count, origin, written)
    })
}
unsafe extern "system" fn characters_narrow(
    handle: HANDLE,
    text: *const u8,
    count: u32,
    origin: COORD,
    written: *mut u32,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        WriteConsoleOutputCharacterA(handle, text, count, origin, written)
    })
}
unsafe extern "system" fn attributes(
    handle: HANDLE,
    values: *const u16,
    count: u32,
    origin: COORD,
    written: *mut u32,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        WriteConsoleOutputAttribute(handle, values, count, origin, written)
    })
}
unsafe extern "system" fn read_wide(
    handle: HANDLE,
    cells: *mut CHAR_INFO,
    size: COORD,
    origin: COORD,
    region: *mut SMALL_RECT,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        ReadConsoleOutputW(handle, cells, size, origin, region)
    })
}
unsafe extern "system" fn read_narrow(
    handle: HANDLE,
    cells: *mut CHAR_INFO,
    size: COORD,
    origin: COORD,
    region: *mut SMALL_RECT,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        ReadConsoleOutputA(handle, cells, size, origin, region)
    })
}
unsafe extern "system" fn read_characters_wide(
    handle: HANDLE,
    text: *mut u16,
    count: u32,
    origin: COORD,
    read: *mut u32,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        ReadConsoleOutputCharacterW(handle, text, count, origin, read)
    })
}
unsafe extern "system" fn read_characters_narrow(
    handle: HANDLE,
    text: *mut u8,
    count: u32,
    origin: COORD,
    read: *mut u32,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        ReadConsoleOutputCharacterA(handle, text, count, origin, read)
    })
}
unsafe extern "system" fn read_attributes(
    handle: HANDLE,
    values: *mut u16,
    count: u32,
    origin: COORD,
    read: *mut u32,
) -> i32 {
    // SAFETY: The original arguments are forwarded unchanged; the OS validates them.
    native(handle, || unsafe {
        ReadConsoleOutputAttribute(handle, values, count, origin, read)
    })
}
