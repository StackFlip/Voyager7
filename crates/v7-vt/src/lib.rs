#![no_std]
//! Safe ownership of libghostty-vt terminals. Build the library explicitly before Cargo;
//! see README.md in this crate. Grid references never escape an immutable borrow.
extern crate alloc;
mod allocator;
pub use allocator::allocation_bytes;
mod dump;
mod ffi;
pub mod graphics;
mod options;
mod png;
pub mod render;
pub mod rendition;
mod win32_mode;
use alloc::string::String;
use core::{ffi::c_void, ptr};
pub use options::Options;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub i32);
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "VT error {}", self.0)
    }
}
impl core::error::Error for Error {}
fn check(code: i32) -> Result<(), Error> {
    if code == 0 { Ok(()) } else { Err(Error(code)) }
}

/// A DECCOLM transition, or a hard reset from 132-column mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ColumnResize {
    pub columns: u16,
    pub rows: u16,
    pub reset: bool,
}

#[derive(Debug)]
pub struct Terminal {
    pub colors: v7_core::colors::Colors,
    raw: *mut c_void,
    pub cmd_directory: v7_core::shell_integration::CmdDirectory,
    win32_mode: win32_mode::Mode,
    selection_pins: [*mut c_void; 2],
    resize_reflow: bool,
    /// The cell size in pixels kitty images are measured in.
    cell_pixels: (u32, u32),
    _allocator: alloc::boxed::Box<ffi::Allocator>,
    replies: alloc::boxed::Box<Replies>,
}
impl Terminal {
    /// Query the cursor maintained by libghostty-vt, in viewport cell coordinates.
    /// # Errors
    /// Returns a terminal query error.
    pub fn cursor_position(&self) -> Result<(u16, u16), Error> {
        let (mut x, mut y) = (0_u16, 0_u16);
        // SAFETY: Public terminal.h cursor getters take u16 output pointers.
        unsafe {
            self.get(3, &mut x)?;
            self.get(4, &mut y)?;
        }
        Ok((x, y))
    }

    /// Whether the next printable character wraps first (DECAWM deferred wrap).
    /// # Errors
    /// Returns a terminal query error.
    pub fn pending_wrap(&self) -> Result<bool, Error> {
        let mut pending = false;
        // SAFETY: Public terminal.h key 5 takes a bool output pointer.
        unsafe {
            self.get(5, &mut pending)?;
        }
        Ok(pending)
    }

    /// Query the grid size in cells. DECCOLM (with mode 40) can change it
    /// to 80 or 132 columns without a host resize.
    /// # Errors
    /// Returns a terminal query error.
    pub fn size(&self) -> Result<(u16, u16), Error> {
        let (mut cols, mut rows) = (0_u16, 0_u16);
        // SAFETY: Public terminal.h size getters take u16 output pointers.
        unsafe {
            self.get(1, &mut cols)?;
            self.get(2, &mut rows)?;
        }
        Ok((cols, rows))
    }

    /// Match `ConPTY`'s keep-cursor-row clear: retain the prompt row and column
    /// at the top of the primary screen, erasing the rest and scrollback.
    /// # Errors
    /// Returns a cursor query error.
    pub fn clear_keep_cursor_row(&mut self) -> Result<(), Error> {
        let (mut x, mut y, mut rows) = (0_u16, 0_u16, 0_u16);
        // SAFETY: Public terminal.h cursor options use u16 outputs.
        unsafe {
            self.get(2, &mut rows)?;
            self.get(3, &mut x)?;
            self.get(4, &mut y)?;
        }
        self.write(b"\x1b[H");
        if y != 0 {
            self.write(alloc::format!("\x1b[{y}M").as_bytes());
        }
        if rows > 1 {
            self.write(b"\x1b[2;1H\x1b[J");
        }
        self.write(b"\x1b[3J");
        self.write(alloc::format!("\x1b[1;{}H", u32::from(x) + 1).as_bytes());
        Ok(())
    }
    /// Create a terminal using Rust's global allocator.
    /// # Panics
    /// Panics if Ghostty violates its successful creation contract.
    /// # Errors
    /// Returns an error for invalid dimensions or allocation failure.
    pub fn new(cols: u16, rows: u16) -> Result<Self, Error> {
        if cols == 0 || rows == 0 {
            return Err(Error(-1));
        }
        let mut raw = ptr::null_mut();
        let allocator = alloc::boxed::Box::new(allocator::allocator());
        // SAFETY: Output is writable; the boxed allocator stays at its address through terminal destruction.
        unsafe {
            check(ffi::ghostty_terminal_new(
                core::ptr::from_ref(allocator.as_ref()),
                &raw mut raw,
                cols,
                rows,
            ))?;
        }
        assert!(!raw.is_null());
        let mut terminal = Self {
            colors: v7_core::colors::Colors::default(),
            raw,
            cmd_directory: v7_core::shell_integration::CmdDirectory::default(),
            win32_mode: win32_mode::Mode::default(),
            selection_pins: [ptr::null_mut(); 2],
            resize_reflow: true,
            cell_pixels: (8, 16),
            _allocator: allocator,
            replies: alloc::boxed::Box::new(Replies {
                bytes: alloc::vec![0; 8192],
                count: 0,
                overflow: false,
                clipboard_response: false,
                clipboard: None,
                hold_serial: 0,
                title_serial: 0,
                column_resize: None,
                withheld: Withheld::default(),
                cell_pixels: (8, 16),
                progress: alloc::vec::Vec::with_capacity(PROGRESS_QUEUE),
                marks: alloc::vec::Vec::with_capacity(MARK_QUEUE),
                awaiting_input: None,
                bells: 0,
                prompts: marks::PromptMarks::new(),
            }),
        };
        let userdata = ptr::from_mut(terminal.replies.as_mut()).cast();
        // SAFETY: Userdata stays boxed until terminal destruction; callback only runs synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(raw, 0, userdata))?;
            check(ffi::ghostty_terminal_set(raw, 1, reply as *const c_void))?;
            check(ffi::ghostty_terminal_set(raw, 4, version as *const c_void))?;
            check(ffi::ghostty_terminal_set(
                raw,
                5,
                title_changed as *const c_void,
            ))?;
        }
        events(raw)?;
        graphics::install_decoders();
        // Ghostty's defaults: images on, every medium readable (ADR 0017).
        terminal.set_image_storage_limit(graphics::STORAGE_LIMIT)?;
        terminal.set_image_media(graphics::Media {
            file: true,
            temporary_directory: None,
            shared_memory: true,
        })?;
        terminal.set_colors(&v7_core::colors::Colors::default())?;
        terminal.init_selection_pins()?;
        Ok(terminal)
    }
    /// Ghostty's `scrollback-limit-bytes` and `scrollback-limit-lines`: None
    /// removes that limit.
    /// # Errors
    /// Returns a VT option error.
    pub fn set_scrollback_limits(
        &mut self,
        bytes: Option<usize>,
        lines: Option<usize>,
    ) -> Result<(), Error> {
        for (key, value) in [(27, bytes), (28, lines)] {
            let pointer = value
                .as_ref()
                .map_or(core::ptr::null(), |v| core::ptr::from_ref(v).cast());
            // SAFETY: Options 27 and 28 take a size_t pointer or NULL (no
            // limit), consumed synchronously.
            unsafe {
                check(ffi::ghostty_terminal_set(self.raw, key, pointer))?;
            }
        }
        Ok(())
    }
    /// Ghostty's `title-report`, `vt-xt-checksum-report` and
    /// `vt-xt-checksum-extension` (XTCHECKSUM's bits, at most 31).
    /// # Errors
    /// Returns a VT option error.
    pub fn set_reports(&mut self, title: bool, checksum: bool, extension: u8) -> Result<(), Error> {
        // SAFETY: Options 32 and 44 take a bool pointer and option 45 a
        // uint8_t pointer, all consumed synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                32,
                core::ptr::from_ref(&title).cast(),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                44,
                core::ptr::from_ref(&checksum).cast(),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                45,
                core::ptr::from_ref(&extension).cast(),
            ))
        }
    }
    /// Ghostty's `cursor-style` and `cursor-style-blink`: what DECSCUSR 0,
    /// RIS and DECSTR return to, applied now unless the program chose a
    /// cursor (`GhosttyTerminalCursorStyle` values for `style`).
    /// # Errors
    /// Returns a VT option error, or an invalid style.
    pub fn set_default_cursor(&mut self, style: i32, blink: bool) -> Result<(), Error> {
        if !(0..=3).contains(&style) {
            return Err(Error(-1));
        }
        // SAFETY: Option 22 takes a GhosttyTerminalCursorStyle pointer and
        // option 23 a bool pointer, both consumed synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                22,
                core::ptr::from_ref(&style).cast(),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                23,
                core::ptr::from_ref(&blink).cast(),
            ))
        }
    }
    /// Match a Backend whose screen cannot retrieve rows from terminal history.
    /// # Errors
    /// Returns a VT option error.
    pub fn set_resize_pull_scrollback(&mut self, enabled: bool) -> Result<(), Error> {
        // SAFETY: Option 40 takes a bool pointer, consumed synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                40,
                core::ptr::from_ref(&enabled).cast(),
            ))
        }
    }
    /// Match a Backend that leaves its main buffer alone while the alternate
    /// buffer is active, and resizes it once on the way back (conhost).
    /// # Errors
    /// Returns a VT option error.
    pub fn set_resize_defer_primary(&mut self, enabled: bool) -> Result<(), Error> {
        // SAFETY: Patched option 50 takes a bool pointer, consumed synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                50,
                core::ptr::from_ref(&enabled).cast(),
            ))
        }
    }
    /// Copy bounded VT query replies. Call after each write batch and resize.
    /// # Errors
    /// Returns an allocation error or insufficient caller capacity.
    pub fn replies(&mut self, output: &mut [u8]) -> Result<usize, Error> {
        if self.replies.overflow || output.len() < self.replies.count {
            return Err(Error(-1));
        }
        let count = self.replies.count;
        if let (Some(target), Some(source)) =
            (output.get_mut(..count), self.replies.bytes.get(..count))
        {
            target.copy_from_slice(source);
        }
        self.replies.count = 0;
        Ok(count)
    }
    /// Send or suppress replies framed as DCS strings (XTVERSION, DA3,
    /// XTGETTCAP, DECRQSS); other replies are unaffected.
    ///
    /// Inbox `ConPTY`'s input parser has no DCS state, so it types a DCS reply
    /// as Alt+P and literal keys. It also answers DA1 itself, ahead of any
    /// forwarded query, so the client has stopped reading by then and the keys
    /// land in the shell.
    pub fn set_dcs_replies(&mut self, enabled: bool) {
        self.replies.withheld.dcs = !enabled;
    }
    /// Answer or ignore XTWINOPS size queries (`CSI 14/16/18 t`, on by
    /// default as in Ghostty). Inbox `ConPTY` types a reply that arrives after
    /// it answered DA1 itself into the shell, as for DCS replies.
    pub fn set_size_reports(&mut self, enabled: bool) {
        self.replies.withheld.size = !enabled;
    }
    /// Pending response bytes; clipboard transactions may explicitly grow storage.
    #[must_use]
    pub fn reply_len(&self) -> usize {
        self.replies.count
    }
    /// Read a DEC private mode using the pinned public C API.
    #[must_use]
    pub fn mode(&self, mode: u16) -> bool {
        if mode == 9001 {
            return self.win32_mode.enabled;
        }
        let mut value = ffi::Mode { mode, value: false };
        // SAFETY: Data tag 37 takes GhosttyTerminalModeConfig.
        unsafe { self.get(37, &mut value).is_ok() && value.value }
    }
    /// Generation of OSC title events, including repeats and empty resets.
    #[must_use]
    pub fn title_serial(&self) -> u64 {
        self.replies.title_serial
    }
    /// Monotonic generation of render holds, including holds in a single write.
    #[must_use]
    pub fn hold_serial(&self) -> u64 {
        self.replies.hold_serial
    }
    /// End a forgotten synchronized-output hold after the embedder's deadline.
    /// # Errors
    /// Returns a VT option error.
    pub fn expire_render_hold(&mut self) -> Result<(), Error> {
        let mode = ffi::Mode {
            mode: 2026,
            value: false,
        };
        // SAFETY: Option 34 takes GhosttyTerminalModeConfig.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                34,
                core::ptr::from_ref(&mode).cast(),
            ))
        }
    }
    /// Read the active screen (0 primary, 1 alternate) from the public C API.
    /// # Errors
    /// Returns a terminal query error.
    pub fn active_screen(&self) -> Result<u32, Error> {
        let mut screen = 0_u32;
        // SAFETY: Terminal data key 6 writes GhosttyTerminalScreen, a C enum.
        unsafe {
            self.get(6, &mut screen)?;
        }
        Ok(screen)
    }
    pub fn write(&mut self, bytes: &[u8]) {
        self.cmd_directory.write(bytes);
        self.win32_mode.write(bytes);
        self.replies.withheld.win32_input = self.win32_mode.enabled;
        // SAFETY: The terminal is uniquely borrowed and the input lives through the call.
        unsafe {
            ffi::ghostty_terminal_vt_write(self.raw, bytes.as_ptr(), bytes.len());
        }
    }
    /// Observe DECCOLM and restore 80 columns during RIS from wide mode.
    /// Inbox `ConPTY` uses `CSI 8` to announce same-height 80/132-column changes.
    /// # Errors
    /// Returns a terminal configuration error.
    pub fn enable_column_resize_requests(&mut self, inbox: bool) -> Result<(), Error> {
        // SAFETY: Options 48 and 49 set the column-mode callback in the pinned VT patch.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                if inbox { 49 } else { 48 },
                column_resize as *const c_void,
            ))
        }
    }

    /// Offer or withdraw the kitty keyboard protocol (on by default, as in Ghostty).
    /// Inbox `ConPTY` cannot parse CSI u input, so there a `CSI ? u` query gets
    /// no reply, as from a terminal without the protocol, and key encoding stays
    /// legacy whatever flags the application pushes.
    pub fn set_kitty_keyboard(&mut self, enabled: bool) {
        self.replies.withheld.kitty_keyboard = !enabled;
    }
    /// Whether keys may be kitty-encoded and `CSI ? u` answered. Never while
    /// the host asked for win32-input-mode (DECSET 9001, bundled `ConPTY`):
    /// keys then reach it as console records and it encodes them itself.
    #[must_use]
    pub fn kitty_keyboard(&self) -> bool {
        !self.replies.withheld.kitty_keyboard && !self.win32_mode.enabled
    }

    /// Consume the final requested size from the bytes written since the last call.
    pub fn take_column_resize_request(&mut self) -> Option<ColumnResize> {
        self.replies.column_resize.take()
    }

    /// Native console grids do not reflow their retained rows when their width changes.
    pub fn set_resize_reflow(&mut self, enabled: bool) {
        self.resize_reflow = enabled;
    }
    /// # Errors
    /// Returns an error for invalid dimensions or allocation failure.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), Error> {
        if cols == 0 || rows == 0 {
            return Err(Error(-1));
        }
        if !self.resize_reflow {
            self.prepare_native_resize(rows)?;
        }
        let restore_wrap = !self.resize_reflow && self.mode(7);
        if restore_wrap {
            self.write(b"\x1b[?7l");
        }
        let (width, height) = self.cell_pixels;
        // SAFETY: The handle is live and uniquely borrowed.
        let result = unsafe {
            check(ffi::ghostty_terminal_resize(
                self.raw, cols, rows, width, height,
            ))
        };
        if restore_wrap {
            self.write(b"\x1b[?7h");
        }
        result
    }
    fn prepare_native_resize(&mut self, rows: u16) -> Result<(), Error> {
        let mut previous_rows = 0_u16;
        // SAFETY: Public terminal data key 2 writes the u16 row count.
        unsafe {
            self.get(2, &mut previous_rows)?;
        }
        if rows >= previous_rows || self.active_screen()? != 0 || self.mode(6) {
            return Ok(());
        }
        let (column, row) = self.cursor_position()?;
        let first_removed = rows.max(row.saturating_add(1));
        if first_removed < previous_rows {
            // Conhost keeps the cursor visible and drops rows below the new
            // viewport. Literal painted spaces otherwise count as text to VT
            // resize and can push a retained top row into history a second time.
            // Clear only rows that the native viewport will no longer display.
            let bytes = alloc::format!(
                "\x1b[{};1H\x1b[0m\x1b[J{}\x1b[{};{}H",
                first_removed + 1,
                self.rendition()?,
                row + 1,
                column + 1
            );
            self.write(bytes.as_bytes());
        }
        Ok(())
    }
    /// Dump the deterministic corpus format. Allocates diagnostic output.
    /// # Errors
    /// Returns any error from reading the terminal state.
    pub fn dump(&self) -> Result<String, Error> {
        dump::dump(self)
    }
    // SAFETY contract: key must designate exactly T in the pinned public header.
    unsafe fn get<T>(&self, key: u32, value: &mut T) -> Result<(), Error> {
        // SAFETY: The caller matches the key and output type; the handle is live.
        unsafe {
            check(ffi::ghostty_terminal_get(
                self.raw,
                key,
                ptr::from_mut(value).cast(),
            ))
        }
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        self.clear_selection_pins();
        // Tracked refs free through the terminal's allocator, dropped next.
        self.replies.prompts.clear();
        // SAFETY: This is the sole owning handle and no references escape it.
        unsafe {
            ffi::ghostty_terminal_free(self.raw);
        }
    }
}

pub mod key;
pub mod mouse;
pub mod paste;

/// Replies a transport cannot deliver, so the terminal must not send them.
#[derive(Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent per-reply switches, set by different backends."
)]
struct Withheld {
    /// The `CSI ? flags u` kitty keyboard reply.
    kitty_keyboard: bool,
    /// The same reply while win32-input-mode is on (`Terminal::kitty_keyboard`).
    win32_input: bool,
    /// Every DCS reply (`ESC P`), such as XTVERSION.
    dcs: bool,
    /// XTWINOPS size reports (`CSI 14/16/18 t`) and mode 2048.
    size: bool,
}
#[derive(Debug)]
struct Replies {
    bytes: alloc::vec::Vec<u8>,
    count: usize,
    overflow: bool,
    clipboard_response: bool,
    hold_serial: u64,
    title_serial: u64,
    column_resize: Option<ColumnResize>,
    withheld: Withheld,
    /// The cell size in pixels size reports give (`Terminal::set_cell_pixels`).
    cell_pixels: (u32, u32),
    /// OSC 9;4 reports since the host last drained them, oldest first.
    progress: alloc::vec::Vec<v7_core::progress::Report>,
    /// OSC 133 steps since the host last drained them, oldest first.
    marks: alloc::vec::Vec<v7_core::command_finish::Mark>,
    /// Whether the last OSC 133 step was `B` or `D` (the shell waits for a
    /// command line); None before the first step.
    awaiting_input: Option<bool>,
    /// BEL characters since the host last asked.
    bells: u32,
    /// Prompt marks for the scrollbar (`marks.rs`).
    prompts: marks::PromptMarks,
    clipboard: Option<alloc::boxed::Box<dyn clipboard::Clipboard>>,
}
unsafe extern "C" fn column_resize(
    _terminal: *mut c_void,
    userdata: *mut c_void,
    columns: u16,
    rows: u16,
    reset: bool,
) {
    // SAFETY: The terminal's boxed Replies is live throughout the callback.
    unsafe { &mut *userdata.cast::<Replies>() }.column_resize = Some(ColumnResize {
        columns,
        rows,
        reset,
    });
}

extern "C" fn version(_terminal: *mut c_void, _userdata: *mut c_void) -> ffi::StringView {
    // Some clients use XTVERSION to infer graphics support from the emulator name.
    const VERSION: &str = concat!("Voyager7 ", env!("CARGO_PKG_VERSION"));
    ffi::StringView {
        pointer: VERSION.as_ptr(),
        len: VERSION.len(),
    }
}

unsafe extern "C" fn reply(
    _terminal: *mut c_void,
    userdata: *mut c_void,
    bytes: *const u8,
    len: usize,
) {
    if len == 0 {
        return;
    }
    // SAFETY: Terminal owns boxed Replies; Ghostty supplies valid bytes for this synchronous callback.
    let (replies, bytes) = unsafe {
        (
            &mut *userdata.cast::<Replies>(),
            core::slice::from_raw_parts(bytes, len),
        )
    };
    // Ghostty passes each reply whole, so its first bytes identify the frame.
    if ((replies.withheld.kitty_keyboard || replies.withheld.win32_input)
        && kitty_keyboard_reply(bytes))
        || (replies.withheld.dcs && bytes.starts_with(b"\x1bP"))
    {
        return;
    }
    let Some(required) = replies.count.checked_add(len) else {
        replies.overflow = true;
        return;
    };
    if required > replies.bytes.len() {
        if !replies.clipboard_response {
            replies.overflow = true;
            return;
        }
        if replies
            .bytes
            .try_reserve(required - replies.bytes.len())
            .is_err()
        {
            replies.overflow = true;
            return;
        }
        replies.bytes.resize(required, 0);
    }
    if let Some(target) = replies
        .bytes
        .get_mut(replies.count..replies.count.saturating_add(len))
    {
        target.copy_from_slice(bytes);
        replies.count += len;
    } else {
        replies.overflow = true;
    }
}

/// `CSI ? flags u`, the only reply ending in `u` after a private `?`.
fn kitty_keyboard_reply(bytes: &[u8]) -> bool {
    bytes
        .strip_prefix(b"\x1b[?")
        .and_then(|rest| rest.strip_suffix(b"u"))
        .is_some_and(|flags| flags.iter().all(u8::is_ascii_digit))
}

#[repr(C)]
struct Scroll {
    tag: u32,
    value: [i64; 2],
}
unsafe extern "C" {
    fn ghostty_terminal_scroll_viewport(terminal: *mut c_void, scroll: Scroll);
}
impl Terminal {
    /// Scroll rows (negative is up), or return to bottom with None.
    pub fn scroll(&mut self, delta: Option<i32>) {
        let scroll = Scroll {
            tag: if delta.is_some() { 2 } else { 1 },
            value: [i64::from(delta.unwrap_or(0)), 0],
        };
        // SAFETY: Tagged union layout matches terminal.h on supported 64-bit targets.
        unsafe {
            ghostty_terminal_scroll_viewport(self.raw, scroll);
        }
    }
    /// Whether any application mouse tracking mode is active.
    #[must_use]
    pub fn mouse_tracking(&self) -> bool {
        [9, 1000, 1002, 1003].iter().any(|&mode| self.mode(mode))
    }
}
pub mod link;
pub mod marks;
pub mod search;
pub mod selection;
pub mod viewport;

mod build_info;
pub mod clipboard;
pub use build_info::{BuildInfo, GHOSTTY_SOURCE, PATCHES, ZIG_VERSION, build_info};

unsafe extern "C" fn render_hold(_terminal: *mut c_void, userdata: *mut c_void, held: bool) {
    if held {
        // SAFETY: Boxed Replies outlives the terminal callback.
        let replies = unsafe { &mut *userdata.cast::<Replies>() };
        replies.hold_serial = replies.hold_serial.wrapping_add(1);
    }
}

impl Terminal {
    /// Apply configured defaults through the public VT API, preserving OSC overrides.
    /// # Errors
    /// Returns a VT option error.
    pub fn set_colors(&mut self, colors: &v7_core::colors::Colors) -> Result<(), Error> {
        use v7_core::colors::Color;
        let cursor = match colors.cursor {
            Some(Color::Rgb(rgb)) => Some(rgb),
            _ => None,
        };
        // SAFETY: The public options consume RGB pointers and the 256-entry array synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                11,
                ptr::from_ref(&colors.foreground).cast(),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                12,
                ptr::from_ref(&colors.background).cast(),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                13,
                cursor
                    .as_ref()
                    .map_or(ptr::null(), |c| ptr::from_ref(c).cast()),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                14,
                ptr::from_ref(&colors.palette).cast(),
            ))?;
        }
        self.colors = colors.clone();
        Ok(())
    }
    /// The current foreground, background and palette, OSC overrides
    /// included, as formatted copies resolve them.
    /// # Errors
    /// Returns a terminal query error.
    pub fn current_colors(&self) -> Result<CurrentColors, Error> {
        let (mut foreground, mut background) = ([0_u8; 3], [0_u8; 3]);
        let mut palette = [[0_u8; 3]; 256];
        // SAFETY: Keys 18, 19 and 21 fill GhosttyColorRgb and its 256-entry array.
        unsafe {
            self.get(18, &mut foreground)?;
            self.get(19, &mut background)?;
            self.get(21, &mut palette)?;
        }
        Ok((foreground, background, palette))
    }
}
/// Foreground, background and the 256-entry palette.
pub type CurrentColors = ([u8; 3], [u8; 3], [[u8; 3]; 256]);
pub mod inspector;
pub use inspector::{CellReport, ColorSource, ScreenReport};

/// Install the event callbacks that report into the terminal's boxed `Replies`.
fn events(raw: *mut c_void) -> Result<(), Error> {
    // SAFETY: Option 30 is the public OSC 9;4 callback, using boxed Replies.
    unsafe {
        check(ffi::ghostty_terminal_set(
            raw,
            30,
            progress_report as *const c_void,
        ))?;
    }
    // SAFETY: Options 2 and 42 are the public bell and semantic-prompt
    // callbacks, using boxed Replies.
    unsafe {
        check(ffi::ghostty_terminal_set(raw, 2, bell as *const c_void))?;
        check(ffi::ghostty_terminal_set(
            raw,
            42,
            semantic_prompt as *const c_void,
        ))?;
    }
    // SAFETY: Option 6 is the public XTWINOPS size callback, using boxed Replies.
    unsafe {
        check(ffi::ghostty_terminal_set(
            raw,
            6,
            size_report as *const c_void,
        ))?;
    }
    // SAFETY: Option 41 is the public render-hold callback, using boxed Replies.
    unsafe {
        check(ffi::ghostty_terminal_set(
            raw,
            41,
            render_hold as *const c_void,
        ))?;
    }
    Ok(())
}

/// OSC 9;4 reports kept between drains. Only the latest few matter: a state
/// replaces the previous one, and pause reads at most the one before it.
pub const PROGRESS_QUEUE: usize = 16;

#[repr(C)]
struct ProgressReport {
    size: usize,
    state: i32,
    progress: i8,
}

unsafe extern "C" fn progress_report(
    _terminal: *mut c_void,
    userdata: *mut c_void,
    report: *const ProgressReport,
) {
    // SAFETY: The terminal owns boxed Replies; Ghostty passes a borrowed
    // sized report for this synchronous callback.
    let (replies, report) = unsafe { (&mut *userdata.cast::<Replies>(), &*report) };
    if report.size < core::mem::size_of::<ProgressReport>() {
        return;
    }
    let Some(report) = u32::try_from(report.state)
        .ok()
        .and_then(|state| v7_core::progress::Report::from_c(state, report.progress))
    else {
        return;
    };
    if replies.progress.len() == PROGRESS_QUEUE {
        replies.progress.remove(0);
    }
    assert!(replies.progress.len() < PROGRESS_QUEUE);
    replies.progress.push(report);
}

impl Terminal {
    /// Hand every OSC 9;4 report since the last call to `apply`, oldest first.
    /// # Panics
    /// Never: the callback bounds the queue.
    pub fn progress_reports(&mut self, mut apply: impl FnMut(v7_core::progress::Report)) {
        assert!(self.replies.progress.len() <= PROGRESS_QUEUE);
        for report in self.replies.progress.drain(..) {
            apply(report);
        }
    }
}

/// `GhosttySizeReportSize`.
#[repr(C)]
struct SizeReport {
    rows: u16,
    columns: u16,
    cell_width: u32,
    cell_height: u32,
}
unsafe extern "C" fn size_report(
    terminal: *mut c_void,
    userdata: *mut c_void,
    out: *mut SizeReport,
) -> bool {
    // SAFETY: The terminal owns boxed Replies; `out` is writable for this
    // synchronous callback, and the size getters only read the terminal.
    unsafe {
        let replies = &*userdata.cast::<Replies>();
        if replies.withheld.size {
            return false;
        }
        let (mut columns, mut rows) = (0_u16, 0_u16);
        if ffi::ghostty_terminal_get(terminal, 1, ptr::from_mut(&mut columns).cast()) != 0
            || ffi::ghostty_terminal_get(terminal, 2, ptr::from_mut(&mut rows).cast()) != 0
        {
            return false;
        }
        let (cell_width, cell_height) = replies.cell_pixels;
        *out = SizeReport {
            rows,
            columns,
            cell_width,
            cell_height,
        };
    }
    true
}

unsafe extern "C" fn title_changed(_terminal: *mut c_void, userdata: *mut c_void) {
    // SAFETY: The terminal owns boxed Replies; this callback is synchronous.
    let replies = unsafe { &mut *userdata.cast::<Replies>() };
    replies.title_serial = replies.title_serial.wrapping_add(1);
}

/// Exact scalar width from the pinned Ghostty Unicode table. Allocation free.
#[must_use]
pub fn codepoint_width(point: char) -> u8 {
    unsafe extern "C" {
        fn ghostty_unicode_codepoint_width(point: u32) -> u8;
    }
    // SAFETY: Pure total C API, taking a Unicode scalar and returning 0, 1, or 2.
    unsafe { ghostty_unicode_codepoint_width(u32::from(point)) }
}

/// OSC 133 steps kept between drains; older ones are dropped first.
pub const MARK_QUEUE: usize = 16;

/// `GhosttyTerminalSemanticPrompt`.
#[repr(C)]
struct SemanticPrompt {
    size: usize,
    kind: i32,
    prompt_kind: i32,
    has_exit_code: bool,
    exit_code: i32,
    command: ffi::StringView,
    error: ffi::StringView,
}

fn push_mark(replies: &mut Replies, mark: v7_core::command_finish::Mark) {
    use v7_core::command_finish::Mark;
    // `B` says the shell waits for a command line. So does `D` where `B`
    // never arrives: the bundled `ConPTY` forwards `C` and `D` but drops the
    // prompt marks `A` and `B`, and cmd's prompt starts with `D`.
    replies.awaiting_input = Some(matches!(mark, Mark::Input | Mark::End(_)));
    if replies.marks.len() == MARK_QUEUE {
        replies.marks.remove(0);
    }
    assert!(replies.marks.len() < MARK_QUEUE);
    replies.marks.push(mark);
}

unsafe extern "C" fn semantic_prompt(
    terminal: *mut c_void,
    userdata: *mut c_void,
    event: *const SemanticPrompt,
) {
    use v7_core::command_finish::Mark;
    // SAFETY: The terminal owns boxed Replies; Ghostty passes a borrowed
    // sized event for this synchronous callback.
    let (replies, event) = unsafe { (&mut *userdata.cast::<Replies>(), &*event) };
    if event.size < core::mem::size_of::<SemanticPrompt>() {
        return;
    }
    let mark = match event.kind {
        1 => Mark::Prompt,
        2 => Mark::Input,
        3 => Mark::Output,
        4 => Mark::End(event.has_exit_code.then_some(event.exit_code)),
        // A kind added later.
        _ => return,
    };
    let exit = event.has_exit_code.then_some(event.exit_code);
    replies
        .prompts
        .event(terminal, event.kind, event.prompt_kind == 0, exit);
    push_mark(replies, mark);
}

unsafe extern "C" fn bell(_terminal: *mut c_void, userdata: *mut c_void) {
    // SAFETY: The terminal owns boxed Replies; this callback is synchronous.
    let replies = unsafe { &mut *userdata.cast::<Replies>() };
    replies.bells = replies.bells.saturating_add(1);
}

impl Terminal {
    /// Hand every OSC 133 step since the last call to `apply`, oldest first.
    /// # Panics
    /// Never: the callback bounds the queue.
    pub fn command_marks(&mut self, mut apply: impl FnMut(v7_core::command_finish::Mark)) {
        assert!(self.replies.marks.len() <= MARK_QUEUE);
        for mark in self.replies.marks.drain(..) {
            apply(mark);
        }
    }
    /// Enter submitted a command line. A shell that marks its prompt but
    /// cannot send `OSC 133;C` (cmd with Voyager7's shell integration)
    /// gets the `C` here, while it waits for input (after `B` or `D`).
    pub fn submit_line(&mut self) {
        if self.cmd_directory.enabled && self.replies.awaiting_input == Some(true) {
            push_mark(&mut self.replies, v7_core::command_finish::Mark::Output);
        }
    }
    /// What shell integration says (Ghostty's `cursorIsAtPrompt`): Some(true)
    /// while the shell waits for a command line on the primary screen,
    /// Some(false) while a command runs, None before any OSC 133 step.
    #[must_use]
    pub fn at_prompt(&self) -> Option<bool> {
        let waiting = self.replies.awaiting_input?;
        // A full-screen program is never at a prompt.
        Some(waiting && self.active_screen().is_ok_and(|s| s == 0))
    }
    /// Whether the program rang the bell (BEL) since the last call.
    pub fn take_bell(&mut self) -> bool {
        core::mem::take(&mut self.replies.bells) != 0
    }
}
