//! Publish native rectangular copy/fill semantics in the same order as VT writes.
use v7_hook::{
    protocol::{Kind, Record},
    transport::Error,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    Globalization::MultiByteToWideChar,
    System::Console::{
        CHAR_INFO, CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleOutputCP,
        GetConsoleScreenBufferInfo, SMALL_RECT, ScrollConsoleScreenBufferA,
        ScrollConsoleScreenBufferW,
    },
};
unsafe fn invoke(
    handle: HANDLE,
    source: *const SMALL_RECT,
    clip: *const SMALL_RECT,
    destination: COORD,
    fill: *const CHAR_INFO,
    narrow: bool,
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
            // SAFETY: Caller pointers are read only after successful native validation.
            unsafe {
                let saved = GetLastError();
                if result != 0 && endpoint.output_vt(buffer) == Some(true) {
                    let mut record = Record::empty(Kind::NativeScroll);
                    record.buffer = entry.map_or(0, |entry| entry.buffer);
                    record.process = windows_sys::Win32::System::Threading::GetCurrentProcessId();
                    encode(handle, source, clip, destination, fill, narrow, &mut record)?;
                    endpoint.send(record)?;
                    patches(endpoint, handle, source, clip, destination, buffer)?;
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
        // SAFETY: LastError is thread-local; preserve original validation errors.
        unsafe {
            SetLastError(error);
        }
        result
    })
    .unwrap_or_else(native)
}
unsafe fn encode(
    handle: HANDLE,
    source: *const SMALL_RECT,
    clip: *const SMALL_RECT,
    destination: COORD,
    fill: *const CHAR_INFO,
    narrow: bool,
    record: &mut Record,
) -> Result<(), Error> {
    // SAFETY: Native API has validated all required pointers and the borrowed console.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        if GetConsoleScreenBufferInfo(handle, &raw mut info) == 0 {
            return Err(Error::OperatingSystem(GetLastError()));
        }
        let source = *source;
        let clip = if clip.is_null() {
            SMALL_RECT {
                Left: 0,
                Top: 0,
                Right: info.dwSize.X - 1,
                Bottom: info.dwSize.Y - 1,
            }
        } else {
            *clip
        };
        let mut character = (*fill).Char.UnicodeChar;
        if narrow {
            let byte = (*fill).Char.AsciiChar;
            if MultiByteToWideChar(
                GetConsoleOutputCP(),
                0,
                (&raw const byte).cast(),
                1,
                &raw mut character,
                1,
            ) == 0
            {
                character = 0xfffd;
            }
        }
        let words = [
            source.Left,
            source.Top,
            source.Right,
            source.Bottom,
            clip.Left,
            clip.Top,
            clip.Right,
            clip.Bottom,
            destination.X,
            destination.Y,
        ];
        for (index, word) in words.iter().enumerate() {
            record
                .data
                .get_mut(index * 2..index * 2 + 2)
                .ok_or(Error::OperatingSystem(13))?
                .copy_from_slice(&word.to_le_bytes());
        }
        for (index, word) in [
            character,
            (*fill).Attributes,
            u16::try_from(info.dwSize.X).map_err(|_| Error::OperatingSystem(13))?,
            u16::try_from(info.dwSize.Y).map_err(|_| Error::OperatingSystem(13))?,
            u16::try_from(info.srWindow.Top).map_err(|_| Error::OperatingSystem(13))?,
            u16::try_from(info.srWindow.Left).map_err(|_| Error::OperatingSystem(13))?,
        ]
        .iter()
        .enumerate()
        {
            record
                .data
                .get_mut(20 + index * 2..22 + index * 2)
                .ok_or(Error::OperatingSystem(13))?
                .copy_from_slice(&word.to_le_bytes());
        }
        record.length = 32;
    }
    Ok(())
}
// Read only target cells whose native source was outside the model's viewport.
// The shared call lock orders these patches before any later VT writer.
unsafe fn patches(
    endpoint: &mut v7_hook::transport::Endpoint,
    handle: HANDLE,
    source: *const SMALL_RECT,
    clip: *const SMALL_RECT,
    destination: COORD,
    buffer: u64,
) -> Result<(), Error> {
    // SAFETY: The original successful scroll validated pointers and read access.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        if GetConsoleScreenBufferInfo(handle, &raw mut info) == 0 {
            return Err(Error::OperatingSystem(GetLastError()));
        }
        let source = *source;
        let viewport = info.srWindow;
        let clip = if clip.is_null() {
            SMALL_RECT {
                Left: 0,
                Top: 0,
                Right: info.dwSize.X - 1,
                Bottom: info.dwSize.Y - 1,
            }
        } else {
            *clip
        };
        let dx = i32::from(destination.X) - i32::from(source.Left);
        let dy = i32::from(destination.Y) - i32::from(source.Top);
        for y in viewport.Top..=viewport.Bottom {
            let needs = |x: i16| {
                let sx = i32::from(x) - dx;
                let sy = i32::from(y) - dy;
                contains(x.into(), y.into(), clip)
                    && contains(sx, sy, source)
                    && sx >= 0
                    && sy >= 0
                    && sx < i32::from(info.dwSize.X)
                    && sy < i32::from(info.dwSize.Y)
                    && !contains(sx, sy, viewport)
            };
            let mut x = viewport.Left;
            while x <= viewport.Right {
                if !needs(x) {
                    x += 1;
                    continue;
                }
                let first = x;
                while x <= viewport.Right && needs(x) && x - first < 512 {
                    x += 1;
                }
                patch_row(
                    endpoint,
                    handle,
                    buffer,
                    viewport,
                    SMALL_RECT {
                        Left: first,
                        Top: y,
                        Right: x - 1,
                        Bottom: y,
                    },
                )?;
            }
        }
    }
    Ok(())
}
fn contains(x: i32, y: i32, rect: SMALL_RECT) -> bool {
    x >= i32::from(rect.Left)
        && x <= i32::from(rect.Right)
        && y >= i32::from(rect.Top)
        && y <= i32::from(rect.Bottom)
}
unsafe fn patch_row(
    endpoint: &mut v7_hook::transport::Endpoint,
    handle: HANDLE,
    buffer: u64,
    viewport: SMALL_RECT,
    expected: SMALL_RECT,
) -> Result<(), Error> {
    let mut record = Record::empty(Kind::NativeCells);
    record.buffer = buffer;
    // SAFETY: This producer remains alive throughout publication.
    record.process = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
    let width = expected.Right - expected.Left + 1;
    record.length = 4 + u32::try_from(width).map_err(|_| Error::OperatingSystem(13))? * 4;
    record
        .data
        .get_mut(..2)
        .ok_or(Error::OperatingSystem(13))?
        .copy_from_slice(&(expected.Left - viewport.Left).to_le_bytes());
    record
        .data
        .get_mut(2..4)
        .ok_or(Error::OperatingSystem(13))?
        .copy_from_slice(&(expected.Top - viewport.Top).to_le_bytes());
    let mut actual = expected;
    // SAFETY: data+4 is CHAR_INFO-aligned and contains space for at most512 cells.
    if unsafe {
        windows_sys::Win32::System::Console::ReadConsoleOutputW(
            handle,
            record
                .data
                .get_mut(4..)
                .ok_or(Error::OperatingSystem(13))?
                .as_mut_ptr()
                .cast(),
            COORD { X: width, Y: 1 },
            COORD { X: 0, Y: 0 },
            &raw mut actual,
        )
    } == 0
    {
        return Err(Error::OperatingSystem(unsafe { GetLastError() }));
    }
    if actual.Left != expected.Left
        || actual.Right != expected.Right
        || actual.Top != expected.Top
        || actual.Bottom != expected.Bottom
    {
        return Err(Error::OperatingSystem(1237));
    }
    endpoint.send(record).map(|_| ())
}
pub unsafe extern "system" fn wide(
    handle: HANDLE,
    source: *const SMALL_RECT,
    clip: *const SMALL_RECT,
    destination: COORD,
    fill: *const CHAR_INFO,
) -> i32 {
    // SAFETY: Original API validates handle, rectangles, and fill data.
    unsafe {
        invoke(handle, source, clip, destination, fill, false, || {
            ScrollConsoleScreenBufferW(handle, source, clip, destination, fill)
        })
    }
}
pub unsafe extern "system" fn narrow(
    handle: HANDLE,
    source: *const SMALL_RECT,
    clip: *const SMALL_RECT,
    destination: COORD,
    fill: *const CHAR_INFO,
) -> i32 {
    // SAFETY: Original API validates pointers and performs the console-code-page conversion.
    unsafe {
        invoke(handle, source, clip, destination, fill, true, || {
            ScrollConsoleScreenBufferA(handle, source, clip, destination, fill)
        })
    }
}
