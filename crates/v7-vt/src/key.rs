//! Allocation-free key encoding after initialization. ABI: pinned ghostty/vt/key.h.
use crate::{Error, Terminal, allocator, check, ffi::Allocator};
use alloc::boxed::Box;
use core::{ffi::c_void, ptr};

/// Physical keys, numbered exactly as the pinned Ghostty key/event.h ABI.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Key(u32);
impl Key {
    pub const UNIDENTIFIED: Self = Self(0);
    pub const BACKQUOTE: Self = Self(1);
    pub const BACKSLASH: Self = Self(2);
    pub const BRACKET_LEFT: Self = Self(3);
    pub const BRACKET_RIGHT: Self = Self(4);
    pub const COMMA: Self = Self(5);
    pub const DIGIT_0: Self = Self(6);
    pub const DIGIT_1: Self = Self(7);
    pub const DIGIT_2: Self = Self(8);
    pub const DIGIT_3: Self = Self(9);
    pub const DIGIT_4: Self = Self(10);
    pub const DIGIT_5: Self = Self(11);
    pub const DIGIT_6: Self = Self(12);
    pub const DIGIT_7: Self = Self(13);
    pub const DIGIT_8: Self = Self(14);
    pub const DIGIT_9: Self = Self(15);
    pub const EQUAL: Self = Self(16);
    pub const INTL_BACKSLASH: Self = Self(17);
    pub const INTL_RO: Self = Self(18);
    pub const INTL_YEN: Self = Self(19);
    pub const A: Self = Self(20);
    pub const B: Self = Self(21);
    pub const C: Self = Self(22);
    pub const D: Self = Self(23);
    pub const E: Self = Self(24);
    pub const F: Self = Self(25);
    pub const G: Self = Self(26);
    pub const H: Self = Self(27);
    pub const I: Self = Self(28);
    pub const J: Self = Self(29);
    pub const K: Self = Self(30);
    pub const L: Self = Self(31);
    pub const M: Self = Self(32);
    pub const N: Self = Self(33);
    pub const O: Self = Self(34);
    pub const P: Self = Self(35);
    pub const Q: Self = Self(36);
    pub const R: Self = Self(37);
    pub const S: Self = Self(38);
    pub const T: Self = Self(39);
    pub const U: Self = Self(40);
    pub const V: Self = Self(41);
    pub const W: Self = Self(42);
    pub const X: Self = Self(43);
    pub const Y: Self = Self(44);
    pub const Z: Self = Self(45);
    pub const MINUS: Self = Self(46);
    pub const PERIOD: Self = Self(47);
    pub const QUOTE: Self = Self(48);
    pub const SEMICOLON: Self = Self(49);
    pub const SLASH: Self = Self(50);
    pub const ALT_LEFT: Self = Self(51);
    pub const ALT_RIGHT: Self = Self(52);
    pub const BACKSPACE: Self = Self(53);
    pub const CAPS_LOCK: Self = Self(54);
    pub const CONTEXT_MENU: Self = Self(55);
    pub const CONTROL_LEFT: Self = Self(56);
    pub const CONTROL_RIGHT: Self = Self(57);
    pub const ENTER: Self = Self(58);
    pub const META_LEFT: Self = Self(59);
    pub const META_RIGHT: Self = Self(60);
    pub const SHIFT_LEFT: Self = Self(61);
    pub const SHIFT_RIGHT: Self = Self(62);
    pub const SPACE: Self = Self(63);
    pub const TAB: Self = Self(64);
    pub const CONVERT: Self = Self(65);
    pub const KANA_MODE: Self = Self(66);
    pub const NON_CONVERT: Self = Self(67);
    pub const DELETE: Self = Self(68);
    pub const END: Self = Self(69);
    pub const HELP: Self = Self(70);
    pub const HOME: Self = Self(71);
    pub const INSERT: Self = Self(72);
    pub const PAGE_DOWN: Self = Self(73);
    pub const PAGE_UP: Self = Self(74);
    pub const ARROW_DOWN: Self = Self(75);
    pub const ARROW_LEFT: Self = Self(76);
    pub const ARROW_RIGHT: Self = Self(77);
    pub const ARROW_UP: Self = Self(78);
    pub const NUM_LOCK: Self = Self(79);
    pub const NUMPAD_0: Self = Self(80);
    pub const NUMPAD_1: Self = Self(81);
    pub const NUMPAD_2: Self = Self(82);
    pub const NUMPAD_3: Self = Self(83);
    pub const NUMPAD_4: Self = Self(84);
    pub const NUMPAD_5: Self = Self(85);
    pub const NUMPAD_6: Self = Self(86);
    pub const NUMPAD_7: Self = Self(87);
    pub const NUMPAD_8: Self = Self(88);
    pub const NUMPAD_9: Self = Self(89);
    pub const NUMPAD_ADD: Self = Self(90);
    pub const NUMPAD_BACKSPACE: Self = Self(91);
    pub const NUMPAD_CLEAR: Self = Self(92);
    pub const NUMPAD_CLEAR_ENTRY: Self = Self(93);
    pub const NUMPAD_COMMA: Self = Self(94);
    pub const NUMPAD_DECIMAL: Self = Self(95);
    pub const NUMPAD_DIVIDE: Self = Self(96);
    pub const NUMPAD_ENTER: Self = Self(97);
    pub const NUMPAD_EQUAL: Self = Self(98);
    pub const NUMPAD_MEMORY_ADD: Self = Self(99);
    pub const NUMPAD_MEMORY_CLEAR: Self = Self(100);
    pub const NUMPAD_MEMORY_RECALL: Self = Self(101);
    pub const NUMPAD_MEMORY_STORE: Self = Self(102);
    pub const NUMPAD_MEMORY_SUBTRACT: Self = Self(103);
    pub const NUMPAD_MULTIPLY: Self = Self(104);
    pub const NUMPAD_PAREN_LEFT: Self = Self(105);
    pub const NUMPAD_PAREN_RIGHT: Self = Self(106);
    pub const NUMPAD_SUBTRACT: Self = Self(107);
    pub const NUMPAD_SEPARATOR: Self = Self(108);
    pub const NUMPAD_UP: Self = Self(109);
    pub const NUMPAD_DOWN: Self = Self(110);
    pub const NUMPAD_RIGHT: Self = Self(111);
    pub const NUMPAD_LEFT: Self = Self(112);
    pub const NUMPAD_BEGIN: Self = Self(113);
    pub const NUMPAD_HOME: Self = Self(114);
    pub const NUMPAD_END: Self = Self(115);
    pub const NUMPAD_INSERT: Self = Self(116);
    pub const NUMPAD_DELETE: Self = Self(117);
    pub const NUMPAD_PAGE_UP: Self = Self(118);
    pub const NUMPAD_PAGE_DOWN: Self = Self(119);
    pub const ESCAPE: Self = Self(120);
    pub const F1: Self = Self(121);
    pub const F2: Self = Self(122);
    pub const F3: Self = Self(123);
    pub const F4: Self = Self(124);
    pub const F5: Self = Self(125);
    pub const F6: Self = Self(126);
    pub const F7: Self = Self(127);
    pub const F8: Self = Self(128);
    pub const F9: Self = Self(129);
    pub const F10: Self = Self(130);
    pub const F11: Self = Self(131);
    pub const F12: Self = Self(132);
    pub const F13: Self = Self(133);
    pub const F14: Self = Self(134);
    pub const F15: Self = Self(135);
    pub const F16: Self = Self(136);
    pub const F17: Self = Self(137);
    pub const F18: Self = Self(138);
    pub const F19: Self = Self(139);
    pub const F20: Self = Self(140);
    pub const F21: Self = Self(141);
    pub const F22: Self = Self(142);
    pub const F23: Self = Self(143);
    pub const F24: Self = Self(144);
    pub const F25: Self = Self(145);
    pub const FN: Self = Self(146);
    pub const FN_LOCK: Self = Self(147);
    pub const PRINT_SCREEN: Self = Self(148);
    pub const SCROLL_LOCK: Self = Self(149);
    pub const PAUSE: Self = Self(150);
    pub const BROWSER_BACK: Self = Self(151);
    pub const BROWSER_FAVORITES: Self = Self(152);
    pub const BROWSER_FORWARD: Self = Self(153);
    pub const BROWSER_HOME: Self = Self(154);
    pub const BROWSER_REFRESH: Self = Self(155);
    pub const BROWSER_SEARCH: Self = Self(156);
    pub const BROWSER_STOP: Self = Self(157);
    pub const EJECT: Self = Self(158);
    pub const LAUNCH_APP_1: Self = Self(159);
    pub const LAUNCH_APP_2: Self = Self(160);
    pub const LAUNCH_MAIL: Self = Self(161);
    pub const MEDIA_PLAY_PAUSE: Self = Self(162);
    pub const MEDIA_SELECT: Self = Self(163);
    pub const MEDIA_STOP: Self = Self(164);
    pub const MEDIA_TRACK_NEXT: Self = Self(165);
    pub const MEDIA_TRACK_PREVIOUS: Self = Self(166);
    pub const POWER: Self = Self(167);
    pub const SLEEP: Self = Self(168);
    pub const AUDIO_VOLUME_DOWN: Self = Self(169);
    pub const AUDIO_VOLUME_MUTE: Self = Self(170);
    pub const AUDIO_VOLUME_UP: Self = Self(171);
    pub const WAKE_UP: Self = Self(172);
    pub const COPY: Self = Self(173);
    pub const CUT: Self = Self(174);
    pub const PASTE: Self = Self(175);
    #[must_use]
    pub const fn code(self) -> u32 {
        self.0
    }
    /// Validate a physical key code crossing the core/VT boundary.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        if code < 176 { Some(Self(code)) } else { None }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Action {
    Release = 0,
    #[default]
    Press = 1,
    Repeat = 2,
}
/// Text is UTF-8 before Ctrl transformations; no control characters.
/// At most `TEXT_BYTES_MAX` bytes; larger IME results must be split by the platform.
pub const TEXT_BYTES_MAX: usize = 256;
/// Resolved key and optional committed text.
#[derive(Clone, Copy, Debug)]
pub struct Event<'a> {
    pub key: Key,
    pub action: Action,
    pub mods: u16,
    pub consumed_mods: u16,
    pub text: &'a str,
    pub composing: bool,
    pub unshifted: Option<char>,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    #[default]
    Off,
    On,
}
impl Mode {
    fn enabled(self) -> bool {
        self == Self::On
    }
}
/// Terminal modes. Voyager7 defaults Alt to an ESC prefix (DEC mode 1036);
/// the bare upstream encoder defaults that option off.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub cursor_application: Mode,
    pub keypad_application: Mode,
    pub ignore_keypad_with_numlock: bool,
    pub alt_escape_prefix: bool,
    pub modify_other_keys_2: bool,
    pub kitty_flags: u8,
    pub backarrow: Mode,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            cursor_application: Mode::Off,
            keypad_application: Mode::Off,
            ignore_keypad_with_numlock: false,
            alt_escape_prefix: true,
            modify_other_keys_2: false,
            kitty_flags: 0,
            backarrow: Mode::Off,
        }
    }
}
#[derive(Debug)]
pub struct Encoder {
    kitty_flags: u8,
    raw: *mut c_void,
    event: *mut c_void,
    _allocator: Box<Allocator>,
}
impl Encoder {
    /// Allocate the encoder and reusable event with the Rust allocator.
    /// # Errors
    /// Returns a Ghostty allocation error.
    /// # Panics
    /// Panics if Ghostty returns a null handle on success.
    pub fn new() -> Result<Self, Error> {
        let allocator = Box::new(allocator::allocator());
        let mut raw = ptr::null_mut();
        let mut event = ptr::null_mut();
        // SAFETY: Writable outputs; boxed allocator stays live until both handles are freed.
        unsafe {
            check(ghostty_key_encoder_new(
                ptr::from_ref(allocator.as_ref()),
                &raw mut raw,
            ))?;
            if let Err(error) = check(ghostty_key_event_new(
                ptr::from_ref(allocator.as_ref()),
                &raw mut event,
            )) {
                ghostty_key_encoder_free(raw);
                return Err(error);
            }
        }
        assert!(!raw.is_null());
        assert!(!event.is_null());
        let mut encoder = Self {
            kitty_flags: 0,
            raw,
            event,
            _allocator: allocator,
        };
        encoder.configure(Options::default());
        Ok(encoder)
    }
    pub fn configure(&mut self, options: Options) {
        self.kitty_flags = options.kitty_flags;
        for (option, value) in [
            (0, options.cursor_application.enabled()),
            (1, options.keypad_application.enabled()),
            (2, options.ignore_keypad_with_numlock),
            (3, options.alt_escape_prefix),
            (4, options.modify_other_keys_2),
            (7, options.backarrow.enabled()),
        ] {
            // SAFETY: These option tags take a bool; all pointers live through the call.
            unsafe {
                ghostty_key_encoder_setopt(self.raw, option, ptr::from_ref(&value).cast());
            }
        }
        // SAFETY: Option 5 takes a uint8_t bitmask.
        unsafe {
            ghostty_key_encoder_setopt(self.raw, 5, ptr::from_ref(&options.kitty_flags).cast());
        }
    }
    pub fn sync_terminal(&mut self, terminal: &Terminal) {
        // SAFETY: Both handles are live; Ghostty reads terminal modes without retaining it.
        unsafe {
            ghostty_key_encoder_setopt_from_terminal(self.raw, terminal.raw);
            crate::ffi::ghostty_terminal_get(
                terminal.raw,
                8,
                ptr::from_mut(&mut self.kitty_flags).cast(),
            );
        }
        if !terminal.kitty_keyboard() {
            self.kitty_flags = 0;
            // SAFETY: Option 5 takes a uint8_t bitmask.
            unsafe {
                ghostty_key_encoder_setopt(self.raw, 5, ptr::from_ref(&self.kitty_flags).cast());
            }
        }
    }
    /// Encode into bounded caller storage. On error no bytes may be consumed.
    /// # Errors
    /// Returns Error(-1) for control text, or a Ghostty error (including insufficient space).
    /// # Panics
    /// Panics if Ghostty writes beyond the buffer length contract.
    pub fn encode(&mut self, event: Event<'_>, output: &mut [u8]) -> Result<usize, Error> {
        if event.text.len() > TEXT_BYTES_MAX {
            return Err(Error(-1));
        }
        if event.text.chars().any(char::is_control) {
            return Err(Error(-1));
        }
        let mut written = 0;
        // SAFETY: Handles are owned; text and output are borrowed for this call only.
        // The borrowed text pointer is cleared before returning, even on errors.
        let result = unsafe {
            ghostty_key_event_set_action(self.event, event.action as u32);
            ghostty_key_event_set_key(self.event, event.key.code());
            ghostty_key_event_set_mods(self.event, event.mods);
            ghostty_key_event_set_consumed_mods(self.event, event.consumed_mods);
            ghostty_key_event_set_composing(self.event, event.composing);
            ghostty_key_event_set_unshifted_codepoint(
                self.event,
                event.unshifted.map_or(0, u32::from),
            );
            ghostty_key_event_set_utf8(self.event, event.text.as_ptr(), event.text.len());
            let result = ghostty_key_encoder_encode(
                self.raw,
                self.event,
                output.as_mut_ptr(),
                output.len(),
                &raw mut written,
            );
            ghostty_key_event_set_utf8(self.event, ptr::null(), 0);
            result
        };
        check(result)?;
        assert!(written <= output.len());
        Ok(self.legacy_control(event, output, written))
    }
    fn legacy_control(&self, event: Event<'_>, output: &mut [u8], written: usize) -> usize {
        // Ghostty key_encode.zig ctrlSeq deliberately uses fixterms for I/M/[.
        // Preserve negotiated kitty and modifyOtherKeys encodings; adapt only legacy CSI u.
        if self.kitty_flags != 0 || event.mods & 15 != 2 || event.action == Action::Release {
            return written;
        }
        let (sequence, byte): (&[u8], u8) = match event.key {
            Key::I => (b"\x1b[105;5u", 9),
            Key::M => (b"\x1b[109;5u", 13),
            Key::BRACKET_LEFT => (b"\x1b[91;5u", 27),
            _ => return written,
        };
        if output.get(..written) == Some(sequence)
            && let Some(first) = output.first_mut()
        {
            *first = byte;
            return 1;
        }
        written
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: Sole owning handles; allocator remains alive throughout destruction.
        unsafe {
            ghostty_key_event_free(self.event);
            ghostty_key_encoder_free(self.raw);
        }
    }
}
unsafe extern "C" {
    fn ghostty_key_encoder_new(allocator: *const Allocator, output: *mut *mut c_void) -> i32;
    fn ghostty_key_encoder_free(encoder: *mut c_void);
    fn ghostty_key_event_new(allocator: *const Allocator, output: *mut *mut c_void) -> i32;
    fn ghostty_key_event_free(event: *mut c_void);
    fn ghostty_key_encoder_setopt(encoder: *mut c_void, option: u32, value: *const c_void);
    fn ghostty_key_encoder_setopt_from_terminal(encoder: *mut c_void, terminal: *mut c_void);
    fn ghostty_key_event_set_action(event: *mut c_void, action: u32);
    fn ghostty_key_event_set_key(event: *mut c_void, key: u32);
    fn ghostty_key_event_set_mods(event: *mut c_void, mods: u16);
    fn ghostty_key_event_set_consumed_mods(event: *mut c_void, mods: u16);
    fn ghostty_key_event_set_composing(event: *mut c_void, composing: bool);
    fn ghostty_key_event_set_utf8(event: *mut c_void, text: *const u8, len: usize);
    fn ghostty_key_event_set_unshifted_codepoint(event: *mut c_void, codepoint: u32);
    fn ghostty_key_encoder_encode(
        encoder: *mut c_void,
        event: *mut c_void,
        output: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> i32;
}
