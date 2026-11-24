//! The console's active screen buffer, when a program activated its own.
//!
//! `CreateFileW("CONOUT$")` always opens the active buffer. Win7 has no API that
//! says whether two console handles name the same buffer, so the fresh handle is
//! compared with the agent's primary by the metadata each reports
//! (`v7_backend_scraper::screen::identify`). The handle is closed again within
//! the same agent tick: holding it would keep a buffer the program closed alive,
//! and conhost only returns to the primary once the last handle is gone.
use crate::windows::Handle;
use core::mem::{size_of, zeroed};
use v7_backend_scraper::screen::{Fingerprint, Observed, identify};
use windows_sys::{
    Win32::{
        Foundation::{GetLastError, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::Console::{
            CONSOLE_CURSOR_INFO, CONSOLE_SCREEN_BUFFER_INFOEX, COORD, GetConsoleCursorInfo,
            GetConsoleScreenBufferInfoEx, SMALL_RECT, SetConsoleScreenBufferSize,
            SetConsoleWindowInfo,
        },
    },
    core::w,
};

fn info(console: HANDLE) -> Result<CONSOLE_SCREEN_BUFFER_INFOEX, u32> {
    // SAFETY: Initialized size-tagged output structure for a live console handle.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = zeroed();
        info.cbSize =
            u32::try_from(size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>()).map_err(|_| 87_u32)?;
        if GetConsoleScreenBufferInfoEx(console, &raw mut info) == 0 {
            return Err(GetLastError());
        }
        Ok(info)
    }
}
fn fingerprint(console: HANDLE) -> Result<Fingerprint, u32> {
    let info = info(console)?;
    // SAFETY: Live console handle and writable cursor metadata.
    let mut cursor: CONSOLE_CURSOR_INFO = unsafe { zeroed() };
    if unsafe { GetConsoleCursorInfo(console, &raw mut cursor) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let window = info.srWindow;
    Ok(Fingerprint {
        size: (info.dwSize.X, info.dwSize.Y),
        window: (window.Left, window.Top, window.Right, window.Bottom),
        cursor: (info.dwCursorPosition.X, info.dwCursorPosition.Y),
        attributes: info.wAttributes,
        cursor_style: (cursor.dwSize, cursor.bVisible != 0),
    })
}
/// Which buffer is active now, with a handle to it when it is not the primary.
/// The handle must be dropped before the agent waits for its next tick.
pub(super) fn observe(primary: HANDLE) -> Result<(Observed, Option<Handle>), u32> {
    // SAFETY: Static terminated device name; a private, non-inheritable handle.
    let active = unsafe {
        CreateFileW(
            w!("CONOUT$"),
            0xc000_0000,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            core::ptr::null(),
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        )
    };
    // The active buffer belongs to some program and may be refused or closed at
    // any moment: that keeps what is shown. An activated buffer created without
    // sharing, by a program the hook cannot attach to, cannot be opened at all
    // (ERROR_SHARING_VIOLATION).
    if active == INVALID_HANDLE_VALUE {
        return Ok((Observed::Unknown, None));
    }
    let active = Handle(active);
    let before = fingerprint(primary)?;
    let Ok(current) = fingerprint(active.0) else {
        return Ok((Observed::Unknown, None));
    };
    let after = fingerprint(primary)?;
    let observed = identify(&before, &current, &after);
    Ok((
        observed,
        (observed == Observed::Alternate).then_some(active),
    ))
}
/// Give an activated buffer the terminal's `cols` by `rows` window, as conhost
/// does when its window is resized. A buffer the size of its window (what
/// `CreateConsoleScreenBuffer` makes) stays exactly that size, so the program
/// gets a `WINDOW_BUFFER_SIZE_EVENT` and redraws; a taller one keeps its rows,
/// and the agent queues that event itself when only the window changed.
pub(super) fn fit(console: HANDLE, keyboard: HANDLE, cols: u16, rows: u16) -> Result<(), u32> {
    let width = i16::try_from(cols).map_err(|_| 87_u32)?;
    let height = i16::try_from(rows).map_err(|_| 87_u32)?;
    let info = info(console)?;
    let window = info.srWindow;
    let shown = window.Bottom - window.Top + 1;
    if window.Right - window.Left + 1 == width
        && shown == height
        && info.dwSize.X == width
        && window.Left == 0
    {
        return Ok(());
    }
    crate::scraper_fit::window(console, width, height)?;
    let buffer_rows = if info.dwSize.Y > shown {
        info.dwSize.Y.max(height)
    } else {
        height
    };
    let top = window.Top.min(buffer_rows - height).max(0);
    // SAFETY: Shrink the window before the buffer, then grow it inside the new buffer.
    unsafe {
        let small = SMALL_RECT {
            Left: 0,
            Top: 0,
            Right: 0,
            Bottom: 0,
        };
        if SetConsoleWindowInfo(console, 1, &raw const small) == 0 {
            return Err(GetLastError());
        }
        if SetConsoleScreenBufferSize(
            console,
            COORD {
                X: width,
                Y: buffer_rows,
            },
        ) == 0
        {
            return Err(GetLastError());
        }
        let rect = SMALL_RECT {
            Left: 0,
            Top: top,
            Right: width - 1,
            Bottom: top + height - 1,
        };
        if SetConsoleWindowInfo(console, 1, &raw const rect) == 0 {
            return Err(GetLastError());
        }
    }
    crate::scraper::announce_resize(
        keyboard,
        crate::scraper::console_size(&info),
        crate::console_input::ConsoleSize {
            buffer: (width, buffer_rows),
            window: (width, height),
        },
    )
}
