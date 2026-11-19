//! Documented linear fills carry their accepted range, even if native cells were unchanged.
use v7_hook::{
    protocol::{Kind, Record},
    transport::Error,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    Globalization::MultiByteToWideChar,
    System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, COORD, FillConsoleOutputAttribute, FillConsoleOutputCharacterA,
        FillConsoleOutputCharacterW, GetConsoleOutputCP, GetConsoleScreenBufferInfo,
    },
};
unsafe fn fill(
    handle: HANDLE,
    point: COORD,
    accepted: *mut u32,
    value: impl Fn() -> u16,
    attributes: bool,
    mut native: impl FnMut() -> i32,
) -> i32 {
    crate::runtime::access(|runtime| {
        let entry = runtime.handle(handle);
        if !runtime.active
            || !entry.is_some_and(|entry| {
                entry.output()
                    && entry.buffer != 0
                    && (entry.vt
                        || runtime
                            .endpoint
                            .as_ref()
                            .is_some_and(v7_hook::transport::Endpoint::legacy_credit))
            })
            || !runtime
                .endpoint
                .as_ref()
                .is_some_and(v7_hook::transport::Endpoint::integrated)
        {
            return native();
        }
        let Some(endpoint) = runtime.endpoint.as_mut() else {
            return 0;
        };
        let buffer = entry.map_or(0, |entry| entry.buffer);
        let result = endpoint.control_call(buffer, |endpoint| {
            let result = native();
            // SAFETY: Only inspect native output after a successful original fill operation.
            unsafe {
                let saved = GetLastError();
                if result != 0
                    && !accepted.is_null()
                    && *accepted != 0
                    && endpoint.output_vt(buffer) == Some(true)
                {
                    let record = encode(handle, point, *accepted, value(), attributes, buffer)?;
                    endpoint.send(record)?;
                } else if result != 0 {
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
        let (result, error) = match result {
            Ok(value) => value,
            Err(Error::Timeout) => (0, 1460),
            Err(Error::OperatingSystem(code)) => (0, code),
            Err(_) => (0, 109),
        };
        // SAFETY: LastError is thread-local; retain native validation failures.
        unsafe {
            SetLastError(error);
        }
        result
    })
    .unwrap_or_else(native)
}
unsafe fn encode(
    handle: HANDLE,
    point: COORD,
    count: u32,
    value: u16,
    attributes: bool,
    buffer: u64,
) -> Result<Record, Error> {
    // SAFETY: The native fill validated the console and accepted count before this metadata query.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        if GetConsoleScreenBufferInfo(handle, &raw mut info) == 0 {
            return Err(Error::OperatingSystem(GetLastError()));
        }
        let mut record = Record::empty(Kind::NativeGrid);
        record.buffer = buffer;
        record.process = windows_sys::Win32::System::Threading::GetCurrentProcessId();
        let mut data = [0_u8; 16];
        for (offset, word) in [
            (0, point.X),
            (2, point.Y),
            (10, info.dwSize.X),
            (12, info.srWindow.Top),
        ] {
            data.get_mut(offset..offset + 2)
                .ok_or(Error::OperatingSystem(13))?
                .copy_from_slice(&word.to_le_bytes());
        }
        data.get_mut(4..8)
            .ok_or(Error::OperatingSystem(13))?
            .copy_from_slice(&count.to_le_bytes());
        data.get_mut(8..10)
            .ok_or(Error::OperatingSystem(13))?
            .copy_from_slice(&value.to_le_bytes());
        data.get_mut(14..16)
            .ok_or(Error::OperatingSystem(13))?
            .copy_from_slice(&u16::from(attributes).to_le_bytes());
        record
            .data
            .get_mut(..16)
            .ok_or(Error::OperatingSystem(13))?
            .copy_from_slice(&data);
        record.length = 16;
        Ok(record)
    }
}
pub unsafe extern "system" fn wide(
    handle: HANDLE,
    value: u16,
    count: u32,
    point: COORD,
    accepted: *mut u32,
) -> i32 {
    // SAFETY: Preserve the native fill's validation and accepted prefix.
    unsafe {
        fill(
            handle,
            point,
            accepted,
            || value,
            false,
            || FillConsoleOutputCharacterW(handle, value, count, point, accepted),
        )
    }
}
pub unsafe extern "system" fn narrow(
    handle: HANDLE,
    value: i8,
    count: u32,
    point: COORD,
    accepted: *mut u32,
) -> i32 {
    // SAFETY: The original single-byte API and conversion both use this console's code page.
    unsafe {
        fill(
            handle,
            point,
            accepted,
            || {
                let mut wide = 0_u16;
                if MultiByteToWideChar(
                    GetConsoleOutputCP(),
                    0,
                    (&raw const value).cast(),
                    1,
                    &raw mut wide,
                    1,
                ) == 0
                {
                    0xfffd
                } else {
                    wide
                }
            },
            false,
            || FillConsoleOutputCharacterA(handle, value, count, point, accepted),
        )
    }
}
pub unsafe extern "system" fn attributes(
    handle: HANDLE,
    value: u16,
    count: u32,
    point: COORD,
    accepted: *mut u32,
) -> i32 {
    // SAFETY: Preserve the native attribute fill's validation and accepted prefix.
    unsafe {
        fill(
            handle,
            point,
            accepted,
            || value,
            true,
            || FillConsoleOutputAttribute(handle, value, count, point, accepted),
        )
    }
}
