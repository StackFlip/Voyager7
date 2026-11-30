//! Pure Win32 keyboard normalization. No Win32 calls, allocation or layout engine.
//!
//! The platform resolves `ToUnicode/WM_CHAR` into one event before calling translate:
//! do not send both the keydown text and its later `WM_CHAR`. `ToUnicode` negative
//! results and `WM_DEADCHAR` use Preedit; only the final composition is Committed.
//! Pass pre-Ctrl text (never a C0 `WM_CHAR`) and a layout-derived unshifted scalar.
//! `WM_IME_COMPOSITION` preedit also uses Preedit (composing=true); `GCS_RESULTSTR`
//! enters once as Committed UTF-8, with unidentified key if no key caused it.
//! UTF-16 decoding and surrogate pairing belong in the platform's bounded buffer.
//! `AltGr` must be identified by the layout/platform, not guessed from Ctrl+Alt:
//! Windows synthesizes left Ctrl with right Alt on `AltGr` layouts.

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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Action {
    Release,
    #[default]
    Press,
    Repeat,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Text<'a> {
    #[default]
    None,
    Preedit,
    Committed(&'a str),
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Sides {
    #[default]
    None,
    Left,
    Right,
    Both,
}
impl Sides {
    fn active(self) -> bool {
        self != Self::None
    }
    fn right(self) -> bool {
        matches!(self, Self::Right | Self::Both)
    }
    fn without_left(self) -> Self {
        if self.right() {
            Self::Right
        } else {
            Self::None
        }
    }
    fn without_right(self) -> Self {
        if matches!(self, Self::Left | Self::Both) {
            Self::Left
        } else {
            Self::None
        }
    }
}
// Independent lock/AltGr flags mirror keyboard state.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: Sides,
    pub ctrl: Sides,
    pub alt: Sides,
    pub win: Sides,
    pub caps_lock: bool,
    pub num_lock: bool,
    pub scroll_lock: bool,
    /// Layout-confirmed `AltGr`; consumes synthetic left Ctrl and right Alt.
    pub altgr: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct WindowsKey<'a> {
    pub repeat_count: u16,
    /// Original C0 character from `WM_CHAR`, before Ghostty normalization.
    pub control_character: Option<u16>,
    pub virtual_key: u16,
    pub scan_code: u8,
    pub extended: bool,
    pub action: Action,
    pub modifiers: Modifiers,
    pub text: Text<'a>,
    pub unshifted: Option<char>,
}
/// Fields mirror `v7-vt::key::Event`; `key.code()` is validated by its `Key::from_code`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event<'a> {
    pub key: Key,
    pub action: Action,
    pub mods: u16,
    pub consumed_mods: u16,
    pub text: &'a str,
    pub composing: bool,
    pub unshifted: Option<char>,
    /// Ctrl and Alt (either side) were down and the layout turned the key into
    /// committed, non-control text: `AltGr` (Windows adds a left Ctrl to right
    /// Alt) or its Ctrl+Alt alias. Typed text wins over keybinds; see
    /// `Bindings::action`. Terminal encoding ignores this flag.
    pub ctrl_alt_text: bool,
}
/// Maximum bytes of resolved text in one key/composition event. The platform
/// splits larger IME results at scalar boundaries before submitting them.
pub const TEXT_BYTES_MAX: usize = 256;
/// Normalize one platform-resolved key event.
/// # Panics
/// Panics if committed text exceeds the platform input buffer contract.
#[must_use]
pub fn translate(input: WindowsKey<'_>) -> Event<'_> {
    let mut modifiers = input.modifiers;
    if modifiers.altgr {
        modifiers.ctrl = modifiers.ctrl.without_left();
        modifiers.alt = modifiers.alt.without_right();
    }
    if let Text::Committed(text) = input.text {
        assert!(text.len() <= TEXT_BYTES_MAX);
    }
    let text = match input.text {
        Text::Committed(text) if !text.chars().any(char::is_control) => text,
        _ => "",
    };
    Event {
        key: physical_key(input),
        action: input.action,
        mods: modifier_bits(modifiers),
        consumed_mods: 0,
        text,
        composing: input.text == Text::Preedit,
        unshifted: input.unshifted,
        ctrl_alt_text: input.modifiers.ctrl.active()
            && input.modifiers.alt.active()
            && !text.is_empty(),
    }
}
fn modifier_bits(m: Modifiers) -> u16 {
    let mut bits = 0;
    for (sides, bit, side) in [
        (m.shift, 1, 64),
        (m.ctrl, 2, 128),
        (m.alt, 4, 256),
        (m.win, 8, 512),
    ] {
        if sides.active() {
            bits |= bit;
        }
        if sides.right() {
            bits |= side;
        }
    }
    if m.caps_lock {
        bits |= 16;
    }
    if m.num_lock {
        bits |= 32;
    }
    bits
}
/// The physical key of a Win32 key message (virtual key, scan code and
/// extended flag), as `translate` finds it, for Settings' shortcut capture.
#[must_use]
pub fn physical(virtual_key: u16, scan_code: u8, extended: bool) -> Key {
    physical_key(WindowsKey {
        repeat_count: 1,
        control_character: None,
        virtual_key,
        scan_code,
        extended,
        action: Action::Press,
        modifiers: Modifiers::default(),
        text: Text::None,
        unshifted: None,
    })
}
/// How Win32 names a physical key for `RegisterHotKey` (ADR 0021).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Win32Key {
    /// A Set-1 scan code and its extended (E0) flag: the platform maps it
    /// to the current layout's virtual key, so the position stays the key.
    Scan(u8, bool),
    /// A virtual key that names the key on every layout (F13, keypad digits).
    Virtual(u16),
}
/// The Win32 key for `key`, the reverse of `translate`'s lookup; None for a
/// key Windows has no code for.
#[must_use]
pub fn win32_key(key: Key) -> Option<Win32Key> {
    if key == Key::PAUSE {
        return Some(Win32Key::Virtual(0x13));
    }
    let virtual_key = || {
        VK_KEYS
            .iter()
            .find(|(_, k)| *k == key)
            .map(|(vk, _)| Win32Key::Virtual(*vk))
    };
    // Keypad digits are VK_NUMPAD0..9 with NumLock on, whatever the layout.
    if KEYPAD.iter().any(|(_, numeric, _)| *numeric == key) {
        return virtual_key();
    }
    if let Some((scan, ..)) = KEYPAD.iter().find(|(_, _, navigation)| *navigation == key) {
        return Some(Win32Key::Scan(*scan, false));
    }
    if let Some((scan, _)) = EXTENDED_KEYS.iter().find(|(_, k)| *k == key) {
        return Some(Win32Key::Scan(*scan, true));
    }
    if let Some((scan, _)) = SCAN_KEYS.iter().find(|(_, k)| *k == key) {
        return Some(Win32Key::Scan(*scan, false));
    }
    virtual_key()
}
fn physical_key(input: WindowsKey<'_>) -> Key {
    // Pause has an E1 prefix, which Win32's extended (E0) flag cannot represent.
    // Its VK disambiguates scan 0x45 from NumLock before the Set-1 lookup.
    if input.virtual_key == 0x13 {
        return Key::PAUSE;
    }
    // NumLock changes VK_NUMPAD* into navigation VKs, but not physical position.
    if input.extended {
        for &(scan, key) in EXTENDED_KEYS {
            if scan == input.scan_code {
                return key;
            }
        }
    } else {
        for &(scan, numeric, navigation) in KEYPAD {
            if scan == input.scan_code {
                return if input.modifiers.num_lock && !(0x21..=0x28).contains(&input.virtual_key) {
                    numeric
                } else {
                    navigation
                };
            }
        }
        for &(scan, key) in SCAN_KEYS {
            if scan == input.scan_code {
                return key;
            }
        }
    }
    for &(vk, key) in VK_KEYS {
        if vk == input.virtual_key {
            return key;
        }
    }
    Key::UNIDENTIFIED
}
// Set-1 scan codes identify physical positions even on AZERTY/QWERTZ layouts.
const SCAN_KEYS: &[(u8, Key)] = &[
    (0x01, Key::ESCAPE),
    (0x02, Key::DIGIT_1),
    (0x03, Key::DIGIT_2),
    (0x04, Key::DIGIT_3),
    (0x05, Key::DIGIT_4),
    (0x06, Key::DIGIT_5),
    (0x07, Key::DIGIT_6),
    (0x08, Key::DIGIT_7),
    (0x09, Key::DIGIT_8),
    (0x0a, Key::DIGIT_9),
    (0x0b, Key::DIGIT_0),
    (0x0c, Key::MINUS),
    (0x0d, Key::EQUAL),
    (0x0e, Key::BACKSPACE),
    (0x0f, Key::TAB),
    (0x10, Key::Q),
    (0x11, Key::W),
    (0x12, Key::E),
    (0x13, Key::R),
    (0x14, Key::T),
    (0x15, Key::Y),
    (0x16, Key::U),
    (0x17, Key::I),
    (0x18, Key::O),
    (0x19, Key::P),
    (0x1a, Key::BRACKET_LEFT),
    (0x1b, Key::BRACKET_RIGHT),
    (0x1c, Key::ENTER),
    (0x1d, Key::CONTROL_LEFT),
    (0x1e, Key::A),
    (0x1f, Key::S),
    (0x20, Key::D),
    (0x21, Key::F),
    (0x22, Key::G),
    (0x23, Key::H),
    (0x24, Key::J),
    (0x25, Key::K),
    (0x26, Key::L),
    (0x27, Key::SEMICOLON),
    (0x28, Key::QUOTE),
    (0x29, Key::BACKQUOTE),
    (0x2a, Key::SHIFT_LEFT),
    (0x2b, Key::BACKSLASH),
    (0x2c, Key::Z),
    (0x2d, Key::X),
    (0x2e, Key::C),
    (0x2f, Key::V),
    (0x30, Key::B),
    (0x31, Key::N),
    (0x32, Key::M),
    (0x33, Key::COMMA),
    (0x34, Key::PERIOD),
    (0x35, Key::SLASH),
    (0x36, Key::SHIFT_RIGHT),
    (0x37, Key::NUMPAD_MULTIPLY),
    (0x38, Key::ALT_LEFT),
    (0x39, Key::SPACE),
    (0x3a, Key::CAPS_LOCK),
    (0x3b, Key::F1),
    (0x3c, Key::F2),
    (0x3d, Key::F3),
    (0x3e, Key::F4),
    (0x3f, Key::F5),
    (0x40, Key::F6),
    (0x41, Key::F7),
    (0x42, Key::F8),
    (0x43, Key::F9),
    (0x44, Key::F10),
    (0x45, Key::NUM_LOCK),
    (0x46, Key::SCROLL_LOCK),
    (0x4a, Key::NUMPAD_SUBTRACT),
    (0x4e, Key::NUMPAD_ADD),
    (0x56, Key::INTL_BACKSLASH),
    (0x57, Key::F11),
    (0x58, Key::F12),
];
const EXTENDED_KEYS: &[(u8, Key)] = &[
    (0x1c, Key::NUMPAD_ENTER),
    (0x1d, Key::CONTROL_RIGHT),
    (0x35, Key::NUMPAD_DIVIDE),
    (0x37, Key::PRINT_SCREEN),
    (0x38, Key::ALT_RIGHT),
    (0x47, Key::HOME),
    (0x48, Key::ARROW_UP),
    (0x49, Key::PAGE_UP),
    (0x4b, Key::ARROW_LEFT),
    (0x4d, Key::ARROW_RIGHT),
    (0x4f, Key::END),
    (0x50, Key::ARROW_DOWN),
    (0x51, Key::PAGE_DOWN),
    (0x52, Key::INSERT),
    (0x53, Key::DELETE),
    (0x5b, Key::META_LEFT),
    (0x5c, Key::META_RIGHT),
    (0x5d, Key::CONTEXT_MENU),
];
const KEYPAD: &[(u8, Key, Key)] = &[
    (0x52, Key::NUMPAD_0, Key::NUMPAD_INSERT),
    (0x4f, Key::NUMPAD_1, Key::NUMPAD_END),
    (0x50, Key::NUMPAD_2, Key::NUMPAD_DOWN),
    (0x51, Key::NUMPAD_3, Key::NUMPAD_PAGE_DOWN),
    (0x4b, Key::NUMPAD_4, Key::NUMPAD_LEFT),
    (0x4c, Key::NUMPAD_5, Key::NUMPAD_BEGIN),
    (0x4d, Key::NUMPAD_6, Key::NUMPAD_RIGHT),
    (0x47, Key::NUMPAD_7, Key::NUMPAD_HOME),
    (0x48, Key::NUMPAD_8, Key::NUMPAD_UP),
    (0x49, Key::NUMPAD_9, Key::NUMPAD_PAGE_UP),
    (0x53, Key::NUMPAD_DECIMAL, Key::NUMPAD_DELETE),
];
/// Explicit Win32 virtual-key fallback for synthetic events without scan codes.
const VK_KEYS: &[(u16, Key)] = &[
    (0x08, Key::BACKSPACE),
    (0x09, Key::TAB),
    (0x0c, Key::NUMPAD_BEGIN),
    (0x0d, Key::ENTER),
    (0x10, Key::SHIFT_LEFT),
    (0x11, Key::CONTROL_LEFT),
    (0x12, Key::ALT_LEFT),
    (0x13, Key::PAUSE),
    (0x14, Key::CAPS_LOCK),
    (0x1b, Key::ESCAPE),
    (0x20, Key::SPACE),
    (0x21, Key::PAGE_UP),
    (0x22, Key::PAGE_DOWN),
    (0x23, Key::END),
    (0x24, Key::HOME),
    (0x25, Key::ARROW_LEFT),
    (0x26, Key::ARROW_UP),
    (0x27, Key::ARROW_RIGHT),
    (0x28, Key::ARROW_DOWN),
    (0x2c, Key::PRINT_SCREEN),
    (0x2d, Key::INSERT),
    (0x2e, Key::DELETE),
    (0x30, Key::DIGIT_0),
    (0x31, Key::DIGIT_1),
    (0x32, Key::DIGIT_2),
    (0x33, Key::DIGIT_3),
    (0x34, Key::DIGIT_4),
    (0x35, Key::DIGIT_5),
    (0x36, Key::DIGIT_6),
    (0x37, Key::DIGIT_7),
    (0x38, Key::DIGIT_8),
    (0x39, Key::DIGIT_9),
    (0x41, Key::A),
    (0x42, Key::B),
    (0x43, Key::C),
    (0x44, Key::D),
    (0x45, Key::E),
    (0x46, Key::F),
    (0x47, Key::G),
    (0x48, Key::H),
    (0x49, Key::I),
    (0x4a, Key::J),
    (0x4b, Key::K),
    (0x4c, Key::L),
    (0x4d, Key::M),
    (0x4e, Key::N),
    (0x4f, Key::O),
    (0x50, Key::P),
    (0x51, Key::Q),
    (0x52, Key::R),
    (0x53, Key::S),
    (0x54, Key::T),
    (0x55, Key::U),
    (0x56, Key::V),
    (0x57, Key::W),
    (0x58, Key::X),
    (0x59, Key::Y),
    (0x5a, Key::Z),
    (0x5b, Key::META_LEFT),
    (0x5c, Key::META_RIGHT),
    (0x5d, Key::CONTEXT_MENU),
    (0x60, Key::NUMPAD_0),
    (0x61, Key::NUMPAD_1),
    (0x62, Key::NUMPAD_2),
    (0x63, Key::NUMPAD_3),
    (0x64, Key::NUMPAD_4),
    (0x65, Key::NUMPAD_5),
    (0x66, Key::NUMPAD_6),
    (0x67, Key::NUMPAD_7),
    (0x68, Key::NUMPAD_8),
    (0x69, Key::NUMPAD_9),
    (0x6a, Key::NUMPAD_MULTIPLY),
    (0x6b, Key::NUMPAD_ADD),
    (0x6c, Key::NUMPAD_SEPARATOR),
    (0x6d, Key::NUMPAD_SUBTRACT),
    (0x6e, Key::NUMPAD_DECIMAL),
    (0x6f, Key::NUMPAD_DIVIDE),
    (0x70, Key::F1),
    (0x71, Key::F2),
    (0x72, Key::F3),
    (0x73, Key::F4),
    (0x74, Key::F5),
    (0x75, Key::F6),
    (0x76, Key::F7),
    (0x77, Key::F8),
    (0x78, Key::F9),
    (0x79, Key::F10),
    (0x7a, Key::F11),
    (0x7b, Key::F12),
    (0x7c, Key::F13),
    (0x7d, Key::F14),
    (0x7e, Key::F15),
    (0x7f, Key::F16),
    (0x80, Key::F17),
    (0x81, Key::F18),
    (0x82, Key::F19),
    (0x83, Key::F20),
    (0x84, Key::F21),
    (0x85, Key::F22),
    (0x86, Key::F23),
    (0x87, Key::F24),
    (0x90, Key::NUM_LOCK),
    (0x91, Key::SCROLL_LOCK),
    (0xa0, Key::SHIFT_LEFT),
    (0xa1, Key::SHIFT_RIGHT),
    (0xa2, Key::CONTROL_LEFT),
    (0xa3, Key::CONTROL_RIGHT),
    (0xa4, Key::ALT_LEFT),
    (0xa5, Key::ALT_RIGHT),
    (0xba, Key::SEMICOLON),
    (0xbb, Key::EQUAL),
    (0xbc, Key::COMMA),
    (0xbd, Key::MINUS),
    (0xbe, Key::PERIOD),
    (0xbf, Key::SLASH),
    (0xc0, Key::BACKQUOTE),
    (0xdb, Key::BRACKET_LEFT),
    (0xdc, Key::BACKSLASH),
    (0xdd, Key::BRACKET_RIGHT),
    (0xde, Key::QUOTE),
    (0xe2, Key::INTL_BACKSLASH),
];

impl Event<'_> {
    /// Selection clearing follows composition or a non-modifier press that sends data.
    #[must_use]
    pub fn is_typing(self, data_sent: bool) -> bool {
        if self.composing {
            return true;
        }
        let modifier = matches!(
            self.key,
            Key::ALT_LEFT
                | Key::ALT_RIGHT
                | Key::CONTROL_LEFT
                | Key::CONTROL_RIGHT
                | Key::META_LEFT
                | Key::META_RIGHT
                | Key::SHIFT_LEFT
                | Key::SHIFT_RIGHT
                | Key::CAPS_LOCK
                | Key::NUM_LOCK
        );
        data_sent && self.action != Action::Release && !modifier
    }
}
