//! Resolve keyboard messages on the UI thread, after `TranslateMessage`.
use crate::text_input::TextInput;
use v7_core::input::{Action, Modifiers, Sides, Text, WindowsKey};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{
        GetKeyState, GetKeyboardLayout, MAPVK_VK_TO_CHAR, MapVirtualKeyExW, VK_PACKET,
    },
    WindowsAndMessaging::{
        MSG, PM_REMOVE, PeekMessageW, WM_CHAR, WM_DEADCHAR, WM_IME_COMPOSITION,
        WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP, WM_SYSCHAR, WM_SYSDEADCHAR, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    },
};
pub(crate) const COMMITTED_SCALAR: u32 = 0x804d;

#[derive(Debug, Default)]
pub(crate) struct Input {
    repeat_count: u16,
    key: u16,
    scan: u8,
    extended: bool,
    action: Option<Action>,
    text: [u8; 8],
    len: usize,
    dead: bool,
    composing: bool,
    modifiers: Modifiers,
    unshifted: Option<char>,
}
fn sides(left: i32, right: i32) -> Sides {
    // SAFETY: Reads this UI thread's keyboard state.
    let (left, right) = unsafe { (GetKeyState(left) < 0, GetKeyState(right) < 0) };
    match (left, right) {
        (true, true) => Sides::Both,
        (true, false) => Sides::Left,
        (false, true) => Sides::Right,
        _ => Sides::None,
    }
}
impl Input {
    pub(crate) fn resolve(&mut self, message: &MSG, text_input: &TextInput) {
        *self = Self {
            composing: text_input.composing(),
            ..Self::default()
        };
        match message.message {
            WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_DEADCHAR | WM_SYSDEADCHAR => {
                if matches!(message.message, WM_DEADCHAR | WM_SYSDEADCHAR) {
                    text_input.clear();
                }
                self.dead = true;
                self.action = Some(Action::Press);
                return;
            }
            WM_CHAR | WM_SYSCHAR => {
                if let Ok(unit) = u16::try_from(message.wParam)
                    && let Some(character) = text_input.push(unit)
                {
                    self.action = Some(Action::Press);
                    self.push_text(character);
                }
                return;
            }
            COMMITTED_SCALAR => {
                text_input.clear();
                if let Some(character) = u32::try_from(message.wParam).ok().and_then(char::from_u32)
                {
                    self.action = Some(Action::Press);
                    self.push_text(character);
                }
                return;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {}
            _ => return,
        }
        // TranslateMessage posts one WM_CHAR per VK_PACKET unit. Consume these
        // in queue order, including when a packet key-up separates the halves.
        if message.wParam == usize::from(VK_PACKET) {
            return;
        }
        if matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) && !self.composing {
            text_input.clear();
        }
        self.resolve_key(message, text_input);
    }
    fn resolve_key(&mut self, message: &MSG, text_input: &TextInput) {
        self.repeat_count = u16::try_from(message.lParam & 0xffff).unwrap_or(1);
        self.key = u16::try_from(message.wParam).unwrap_or(0);
        self.scan = u8::try_from((message.lParam >> 16) & 255).unwrap_or(0);
        self.extended = message.lParam & (1 << 24) != 0;
        self.action = Some(if matches!(message.message, WM_KEYUP | WM_SYSKEYUP) {
            Action::Release
        } else if message.lParam & (1 << 30) != 0 {
            Action::Repeat
        } else {
            Action::Press
        });
        // SAFETY: Keyboard APIs read the current thread's state and layout.
        unsafe {
            self.modifiers = Modifiers {
                shift: sides(0xa0, 0xa1),
                ctrl: sides(0xa2, 0xa3),
                alt: sides(0xa4, 0xa5),
                win: sides(0x5b, 0x5c),
                caps_lock: GetKeyState(0x14) & 1 != 0,
                num_lock: GetKeyState(0x90) & 1 != 0,
                scroll_lock: GetKeyState(0x91) & 1 != 0,
                altgr: false,
            };
            self.unshifted = char::from_u32(
                MapVirtualKeyExW(u32::from(self.key), MAPVK_VK_TO_CHAR, GetKeyboardLayout(0))
                    & 0x7fff_ffff,
            )
            .map(|c| c.to_ascii_lowercase());
            if self.action == Some(Action::Release) || self.composing {
                return;
            }
            self.translated(message.hwnd, text_input);
        }
    }
    /// A key-down's physical key and modifiers for a keybind lookup, leaving
    /// its characters queued for the control that has focus (the find bar's
    /// field). `AltGr` chords, which type text, are left alone.
    pub(crate) fn chord(message: &MSG) -> Option<Self> {
        if !matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
            return None;
        }
        let mut input = Self {
            composing: true,
            ..Self::default()
        };
        input.resolve_key(message, &TextInput::default());
        input.composing = false;
        if input.modifiers.ctrl != Sides::None
            && matches!(input.modifiers.alt, Sides::Right | Sides::Both)
        {
            return None;
        }
        Some(input)
    }
    fn translated(&mut self, window: windows_sys::Win32::Foundation::HWND, text_input: &TextInput) {
        let mut units = [0_u16; 2];
        let mut count = 0;
        for unit in &mut units {
            let mut translated = MSG::default();
            // SAFETY: Only remove character messages for this thread's live window.
            unsafe {
                if PeekMessageW(&raw mut translated, window, WM_CHAR, WM_DEADCHAR, PM_REMOVE) == 0
                    && PeekMessageW(
                        &raw mut translated,
                        window,
                        WM_SYSCHAR,
                        WM_SYSDEADCHAR,
                        PM_REMOVE,
                    ) == 0
                {
                    break;
                }
            }
            if matches!(translated.message, WM_DEADCHAR | WM_SYSDEADCHAR) {
                self.dead = true;
                break;
            }
            let Ok(value) = u16::try_from(translated.wParam) else {
                break;
            };
            *unit = value;
            count += 1;
        }
        let units = units.get(..count).unwrap_or(&[]);
        for unit in units {
            if let Some(character) = text_input.push(*unit) {
                self.push_text(character);
            }
        }
        if !units.is_empty() && self.len == 0 && !self.dead {
            self.action = None;
        }
        if self.modifiers.ctrl != Sides::None
            && matches!(self.modifiers.alt, Sides::Right | Sides::Both)
            && let Some(character) = units.first()
        {
            // SAFETY: Reads the active layout's character mapping without changing dead-key state.
            let mapping = unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::VkKeyScanExW(
                    *character,
                    GetKeyboardLayout(0),
                )
            };
            self.modifiers.altgr = mapping != -1 && (mapping >> 8) & 6 == 6;
        }
    }

    fn push_text(&mut self, character: char) {
        let mut bytes = [0; 4];
        let text = character.encode_utf8(&mut bytes);
        if let Some(target) = self.text.get_mut(self.len..self.len + text.len()) {
            target.copy_from_slice(text.as_bytes());
            self.len += text.len();
        }
    }

    pub(crate) fn event(&self) -> Option<WindowsKey<'_>> {
        let action = self.action?;
        let text = core::str::from_utf8(self.text.get(..self.len)?).ok()?;
        let control_character = text
            .chars()
            .next()
            .filter(|c| c.is_control())
            .and_then(|c| u16::try_from(u32::from(c)).ok());
        // Ctrl text is encoded from the layout's unmodified character, never WM_CHAR's C0.
        let text = if text.chars().any(char::is_control) {
            ""
        } else {
            text
        };
        Some(WindowsKey {
            control_character,
            repeat_count: self.repeat_count.max(1),
            virtual_key: self.key,
            scan_code: self.scan,
            extended: self.extended,
            action,
            modifiers: self.modifiers,
            text: if self.dead || (self.composing && self.key != 0) {
                Text::Preedit
            } else {
                Text::Committed(text)
            },
            unshifted: self.unshifted,
        })
    }
}

/// Copy Unicode clipboard text into caller-provided bounded UTF-8 storage.
/// # Errors
/// Returns clipboard unavailable, malformed Unicode or capacity exceeded.
pub fn clipboard(output: &mut [u8]) -> Result<usize, u32> {
    use windows_sys::Win32::System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        Memory::{GlobalLock, GlobalUnlock},
    };
    // SAFETY: Clipboard stays open while the Unicode allocation is locked and read.
    unsafe {
        if OpenClipboard(core::ptr::null_mut()) == 0 {
            return Err(5);
        }
        let handle = GetClipboardData(13);
        let pointer = GlobalLock(handle).cast::<u16>();
        let result = if pointer.is_null() {
            Err(5)
        } else {
            clipboard_copy(pointer, output)
        };
        if !pointer.is_null() {
            GlobalUnlock(handle);
        }
        CloseClipboard();
        result
    }
}
unsafe fn clipboard_copy(pointer: *const u16, output: &mut [u8]) -> Result<usize, u32> {
    // SAFETY: The caller holds the clipboard allocation locked. GlobalSize bounds reads.
    let bytes = unsafe {
        windows_sys::Win32::System::Memory::GlobalSize(
            windows_sys::Win32::System::DataExchange::GetClipboardData(13),
        )
    };
    let mut length = 0;
    let bound = bytes / 2;
    for index in 0..bound {
        // SAFETY: Index is bounded by the locked allocation's size.
        if unsafe { *pointer.add(index) } == 0 {
            length = index;
            break;
        }
        if index + 1 == bound {
            return Err(122);
        }
    }
    // SAFETY: length was bounded by allocation size above.
    let units = unsafe { core::slice::from_raw_parts(pointer, length) };
    let mut count = 0;
    for character in char::decode_utf16(units.iter().copied()) {
        let character = character.map_err(|_| 13_u32)?;
        let mut bytes = [0; 4];
        let text = character.encode_utf8(&mut bytes);
        output
            .get_mut(count..count + text.len())
            .ok_or(122_u32)?
            .copy_from_slice(text.as_bytes());
        count += text.len();
    }
    Ok(count)
}

/// Publish bounded UTF-8 text as Windows 7 `CF_UNICODETEXT`.
/// # Errors
/// Returns clipboard unavailable or allocation failure.
pub fn set_clipboard(window: &crate::Window, text: &str) -> Result<(), u32> {
    set_clipboard_owner(window.handle(), text)
}
/// [`set_clipboard`] with rich formats alongside (`set_clipboard_formats`).
/// # Errors
/// Returns clipboard unavailable or allocation failure.
pub fn set_clipboard_rich(
    window: &crate::Window,
    text: &str,
    formats: &[(&str, &[u8])],
) -> Result<(), u32> {
    set_clipboard_formats(window.handle(), text, formats)
}
/// Publish text using a live Win32 owner window handle.
/// # Errors
/// Returns clipboard or allocation failure.
// HWND is an opaque OS handle; Win32 validates it, Rust never dereferences it.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn set_clipboard_owner(
    owner: windows_sys::Win32::Foundation::HWND,
    text: &str,
) -> Result<(), u32> {
    set_clipboard_formats(owner, text, &[])
}
/// Publish text as `CF_UNICODETEXT` together with registered byte formats,
/// each (`RegisterClipboardFormatW` name, bytes) and NUL terminated, such
/// as "HTML Format" (`CF_HTML`) and "Rich Text Format". A rich format that
/// cannot be published is dropped; the text decides success.
/// # Errors
/// Returns clipboard or allocation failure.
// HWND is an opaque OS handle; Win32 validates it, Rust never dereferences it.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn set_clipboard_formats(
    owner: windows_sys::Win32::Foundation::HWND,
    text: &str,
    formats: &[(&str, &[u8])],
) -> Result<(), u32> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    let count = text.encode_utf16().count().checked_add(1).ok_or(8_u32)?;
    let size = count.checked_mul(2).ok_or(8_u32)?;
    let handle = global(size, |pointer| {
        // GlobalAlloc memory is aligned for any scalar type.
        #[allow(clippy::cast_ptr_alignment)]
        let pointer = pointer.cast::<u16>();
        for (index, unit) in text.encode_utf16().chain(core::iter::once(0)).enumerate() {
            // SAFETY: `size` holds every unit and the terminator.
            unsafe { pointer.add(index).write(unit) };
        }
    })?;
    // Rich formats are filled before the clipboard opens; one that cannot be
    // allocated is left out.
    let mut rich = alloc::vec::Vec::with_capacity(formats.len());
    for (name, bytes) in formats {
        let data = bytes.len().checked_add(1).and_then(|size| {
            global(size, |pointer| {
                // SAFETY: `size` holds the bytes and their NUL.
                unsafe {
                    core::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
                    pointer.add(bytes.len()).write(0);
                }
            })
            .ok()
        });
        if let Some(data) = data {
            let name: alloc::vec::Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            rich.push((name, data));
        }
    }
    // SAFETY: Each handle is published or freed exactly once; the clipboard
    // is closed on every path after a successful open.
    unsafe {
        let free = |rich: &[(
            alloc::vec::Vec<u16>,
            windows_sys::Win32::Foundation::HGLOBAL,
        )]| {
            for (_, data) in rich {
                GlobalFree(*data);
            }
        };
        if OpenClipboard(owner) == 0 {
            GlobalFree(handle);
            free(&rich);
            return Err(5);
        }
        let success = EmptyClipboard() != 0 && !SetClipboardData(13, handle).is_null();
        if !success {
            CloseClipboard();
            GlobalFree(handle);
            free(&rich);
            return Err(5);
        }
        for (name, data) in &rich {
            let format = RegisterClipboardFormatW(name.as_ptr());
            if format == 0 || SetClipboardData(format, *data).is_null() {
                GlobalFree(*data);
            }
        }
        CloseClipboard();
    }
    Ok(())
}
/// A movable global allocation of `size` bytes, filled while locked.
fn global(
    size: usize,
    fill: impl FnOnce(*mut u8),
) -> Result<windows_sys::Win32::Foundation::HGLOBAL, u32> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    // SAFETY: The allocation is locked while `fill` writes at most `size` bytes.
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, size);
        if handle.is_null() {
            return Err(8);
        }
        let pointer = GlobalLock(handle).cast::<u8>();
        if pointer.is_null() {
            GlobalFree(handle);
            return Err(8);
        }
        fill(pointer);
        GlobalUnlock(handle);
        Ok(handle)
    }
}

/// Confirm a potentially command-executing paste. The dialog is owned by the
/// terminal window, so the window is disabled (no input reaches it) until the
/// answer; its procedures still paint and run timers meanwhile. Cancel is the
/// default, as in Ghostty.
#[must_use]
pub fn confirm_paste(window: &crate::Window, title: &str, message: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
    };
    let title: alloc::vec::Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let message: alloc::vec::Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Both strings are NUL terminated and live for the modal call; the
    // owner is this thread's live top-level window.
    unsafe {
        MessageBoxW(
            window.handle(),
            message.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

/// Whether `path` names an existing folder.
#[must_use]
pub fn is_folder(path: &str) -> bool {
    let path: alloc::vec::Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The path is NUL terminated and lives for the call.
    let attributes =
        unsafe { windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(path.as_ptr()) };
    attributes != u32::MAX && attributes & 0x10 != 0
}

/// Whether a file or folder exists at `path`.
#[must_use]
pub fn path_exists(path: &str) -> bool {
    let path: alloc::vec::Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The path is NUL terminated and lives for the call.
    let attributes =
        unsafe { windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(path.as_ptr()) };
    attributes != u32::MAX
}

/// Open a link target with its registered handler (`ShellExecuteW` "open",
/// as Ghostty's Windows opener `url.dll,FileProtocolHandler`). The result
/// is kept in the window's `V7LinkOpenResult` property for tests.
pub fn shell_open(window: &crate::Window, target: &str) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SetPropW};
    let target: alloc::vec::Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The target is NUL terminated and lives for the call; the
    // owner is this thread's live top-level window.
    unsafe {
        let result = ShellExecuteW(
            window.handle(),
            windows_sys::w!("open"),
            target.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            1,
        );
        SetPropW(window.handle(), windows_sys::w!("V7LinkOpenResult"), result);
    }
}

/// Read clipboard with an explicit allocation bounded by its Win32 allocation size.
/// # Errors
/// Returns clipboard, Unicode or allocation errors.
pub fn clipboard_bytes() -> Result<alloc::vec::Vec<u8>, u32> {
    use windows_sys::Win32::System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    };
    // SAFETY: Clipboard is held open while size, lock and decoding are performed.
    unsafe {
        if OpenClipboard(core::ptr::null_mut()) == 0 {
            return Err(5);
        }
        let handle = GetClipboardData(13);
        let pointer = GlobalLock(handle).cast::<u16>();
        let result = if pointer.is_null() {
            Err(5)
        } else {
            let capacity = GlobalSize(handle).checked_mul(2).ok_or(8_u32);
            capacity.and_then(|capacity| {
                let mut bytes = alloc::vec::Vec::new();
                bytes.try_reserve_exact(capacity).map_err(|_| 8_u32)?;
                bytes.resize(capacity, 0);
                let count = clipboard_copy(pointer, &mut bytes)?;
                bytes.truncate(count);
                Ok(bytes)
            })
        };
        if !pointer.is_null() {
            GlobalUnlock(handle);
        }
        CloseClipboard();
        result
    }
}

/// Ask before an application accesses the clipboard.
#[must_use]
pub fn confirm_clipboard(read: bool) -> bool {
    let title: alloc::vec::Vec<u16> = "Voyager7 clipboard access\0".encode_utf16().collect();
    let message = if read {
        "Allow the application to read your clipboard?\0"
    } else {
        "Allow the application to replace your clipboard?\0"
    };
    let message: alloc::vec::Vec<u16> = message.encode_utf16().collect();
    // SAFETY: Strings are NUL terminated and live for the modal call.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            core::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            0x124,
        ) == 6
    }
}
