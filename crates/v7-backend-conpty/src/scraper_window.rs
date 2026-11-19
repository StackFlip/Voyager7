//! Where the agent's hidden console window sits while VT output owns it.
//!
//! A hooked cursor query reports the VT cursor in buffer coordinates, offset by
//! the native `srWindow.Top`. crossterm 0.29 (Nushell, Reedline) converts a row
//! to window coordinates only when it lies past the window height, so with a
//! window top inside the first screenful every row near the top reads `top`
//! rows too low, and the prompt is drawn that far below the output.
//! Conhost's own window follows the cursor and returns to the buffer start on
//! ED 3, so it rarely stays there. The hidden window never moves for VT output,
//! and keeps whatever top cmd left before the VT program started.

/// The window top to move to before answering a VT cursor query, or None when
/// `top` already reads correctly: 0, or at least one screenful down. The new top
/// is the row below the current window, so it holds no native text above the cursor.
#[must_use]
pub(crate) fn vt_window_top(top: i16, rows: i16, buffer_rows: i16) -> Option<i16> {
    if top <= 0 || rows <= 0 || top >= rows {
        return None;
    }
    let moved = top.checked_add(rows)?;
    (moved.checked_add(rows)? <= buffer_rows).then_some(moved)
}

/// Move the window to `vt_window_top` and keep the native cursor on the VT cursor,
/// as the VT-to-native mirror does, so native writers and echo stay in step.
#[cfg(windows)]
pub(crate) fn settle(
    console: windows_sys::Win32::Foundation::HANDLE,
    column: u16,
    row: u16,
) -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Console::{
            CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo, SMALL_RECT,
            SetConsoleCursorPosition, SetConsoleWindowInfo,
        },
    };
    // SAFETY: Agent-owned console handle and a writable POD output structure.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { core::mem::zeroed() };
    if unsafe { GetConsoleScreenBufferInfo(console, &raw mut info) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let window = info.srWindow;
    let rows = window.Bottom - window.Top + 1;
    let Some(top) = vt_window_top(window.Top, rows, info.dwSize.Y) else {
        return Ok(());
    };
    let moved = SMALL_RECT {
        Left: window.Left,
        Top: top,
        Right: window.Right,
        Bottom: top + rows - 1,
    };
    let column = i16::try_from(column)
        .map_err(|_| 87_u32)?
        .min(window.Right - window.Left);
    let row = i16::try_from(row).map_err(|_| 87_u32)?.min(rows - 1);
    // SAFETY: The rectangle keeps the window size and lies inside the buffer; the
    // cursor is set after the move, inside the new window, so conhost scrolls nothing.
    unsafe {
        if SetConsoleWindowInfo(console, 1, &raw const moved) == 0
            || SetConsoleCursorPosition(
                console,
                COORD {
                    X: window.Left + column,
                    Y: top + row,
                },
            ) == 0
        {
            return Err(GetLastError());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::vt_window_top;

    /// crossterm 0.29 `cursor::position` on Windows (`parse_relative_y`): it keeps
    /// the row when it is at most the window's `Bottom - Top`, that is below `rows`.
    fn crossterm_row(reported: i16, top: i16, rows: i16) -> i16 {
        if reported < rows {
            reported
        } else {
            reported - top
        }
    }

    #[test]
    fn hooked_cursor_rows_read_back_as_vt_rows_after_settling() {
        let (rows, buffer) = (42, 2048);
        // cmd scrolled 11 rows before nu started; nu then cleared to row 0.
        for top in [0, 1, 11, 41, 42, 52, 2000] {
            let settled = vt_window_top(top, rows, buffer).unwrap_or(top);
            for vt_row in 0..rows {
                assert_eq!(
                    crossterm_row(vt_row + settled, settled, rows),
                    vt_row,
                    "top {top} settled {settled} row {vt_row}"
                );
            }
        }
    }

    #[test]
    fn only_a_top_inside_the_first_screenful_moves() {
        assert_eq!(vt_window_top(0, 42, 2048), None);
        assert_eq!(vt_window_top(11, 42, 2048), Some(53));
        assert_eq!(vt_window_top(41, 42, 2048), Some(83));
        assert_eq!(vt_window_top(42, 42, 2048), None);
        assert_eq!(vt_window_top(300, 24, 2048), None);
        // A buffer a program shrank below two more screenfuls stays where it is.
        assert_eq!(vt_window_top(11, 42, 94), None);
        assert_eq!(vt_window_top(11, 42, 95), Some(53));
    }
}
