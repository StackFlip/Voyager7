//! Native access validation and ordered model queries share the output call lock.
use v7_hook::transport::{Endpoint, Error};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, CONSOLE_SCREEN_BUFFER_INFOEX, GetConsoleScreenBufferInfo,
        GetConsoleScreenBufferInfoEx,
    },
};
fn failure(error: Error) -> u32 {
    match error {
        Error::OperatingSystem(code) => code,
        Error::Timeout => 1460,
        _ => 109,
    }
}
fn dispatch(
    handle: HANDLE,
    saved: u32,
    mut native: impl FnMut() -> i32,
    mut apply: impl FnMut(u64) -> Result<(), u32>,
) -> i32 {
    let result = crate::runtime::access(|runtime| {
        let entry = runtime.handle(handle);
        if !runtime.active
            || !entry.is_some_and(|entry| entry.output() && entry.buffer != 0)
            || !runtime.endpoint.as_ref().is_some_and(Endpoint::integrated)
        {
            // SAFETY: Restore caller state before the native validation/fallback.
            unsafe {
                SetLastError(saved);
            }
            let result = native();
            return Ok((result, unsafe { GetLastError() }));
        }
        let buffer = entry.map_or(0, |entry| entry.buffer);
        let endpoint = runtime.endpoint.as_mut().ok_or(109_u32)?;
        endpoint
            .serialize_call(|endpoint| {
                // SAFETY: Restore the original native API state before revalidating after lock/pause waits.
                unsafe {
                    SetLastError(saved);
                }
                let result = native();
                // SAFETY: Capture the native failure/success state immediately.
                let error = unsafe { GetLastError() };
                if result == 0 {
                    return Ok((result, error));
                }
                if endpoint.buffer_mode(buffer) == Some(true) {
                    // SAFETY: serialize_call exclusively owns the call lock and single cursor-response slot.
                    let packed = unsafe { endpoint.query_held(buffer) }?;
                    // Echo can move the native window while the listener answers; refresh its projection after the reply.
                    unsafe {
                        SetLastError(saved);
                    }
                    if native() == 0 {
                        return Ok((0, unsafe { GetLastError() }));
                    }
                    apply(packed).map_err(Error::OperatingSystem)?;
                }
                Ok((result, error))
            })
            .map_err(failure)
    });
    let result = if let Some(result) = result {
        result
    } else {
        // SAFETY: Native validation still takes precedence if observation was disabled by recovery.
        unsafe {
            SetLastError(saved);
        }
        let result = native();
        if result == 0 {
            Err(unsafe { GetLastError() })
        } else {
            Err(109)
        }
    };
    let (result, error) = match result {
        Ok(value) => value,
        Err(error) => (0, error),
    };
    // SAFETY: LastError is thread-local, including explicit timeout/transport failures.
    unsafe {
        SetLastError(error);
    }
    result
}
fn coordinates(packed: u64) -> Result<(i16, i16, u16), u32> {
    Ok((
        i16::try_from(packed & 0xffff).map_err(|_| 13_u32)?,
        i16::try_from((packed >> 16) & 0xffff).map_err(|_| 13_u32)?,
        u16::try_from((packed >> 32) & 0xffff).map_err(|_| 13_u32)?,
    ))
}
pub unsafe extern "system" fn info(handle: HANDLE, output: *mut CONSOLE_SCREEN_BUFFER_INFO) -> i32 {
    // SAFETY: The original API validates caller pointers/access before any observer query, and again after waits.
    unsafe {
        let saved = GetLastError();
        dispatch(
            handle,
            saved,
            || GetConsoleScreenBufferInfo(handle, output),
            |packed| {
                let (x, y, attributes) = coordinates(packed)?;
                (*output).dwCursorPosition.X =
                    x.checked_add((*output).srWindow.Left).ok_or(13_u32)?;
                (*output).dwCursorPosition.Y =
                    y.checked_add((*output).srWindow.Top).ok_or(13_u32)?;
                (*output).wAttributes = attributes;
                Ok(())
            },
        )
    }
}
pub unsafe extern "system" fn extended(
    handle: HANDLE,
    output: *mut CONSOLE_SCREEN_BUFFER_INFOEX,
) -> i32 {
    // SAFETY: Native validation includes the size-tagged output, both before and after observer waits.
    unsafe {
        let saved = GetLastError();
        dispatch(
            handle,
            saved,
            || GetConsoleScreenBufferInfoEx(handle, output),
            |packed| {
                let (x, y, attributes) = coordinates(packed)?;
                (*output).dwCursorPosition.X =
                    x.checked_add((*output).srWindow.Left).ok_or(13_u32)?;
                (*output).dwCursorPosition.Y =
                    y.checked_add((*output).srWindow.Top).ok_or(13_u32)?;
                (*output).wAttributes = attributes;
                Ok(())
            },
        )
    }
}
