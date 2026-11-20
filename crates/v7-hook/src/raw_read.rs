//! Raw console reads (no `ENABLE_LINE_INPUT`) one unit at a time.
//!
//! Win7 conhost mangles a raw `ReadFile`, `ReadConsoleA` or `ReadConsoleW` that finds two or
//! more characters already queued: the second unit is garbage and the last character is lost
//! (measured: `abcdefgh` reads back as `a\0bcdefg`). A read that has to wait, or that has room
//! for one unit, is exact. Reading one unit per native call therefore returns the bytes verbatim.
//!
//! Conhost also drops every `VK_ESCAPE` key-down from these reads, so the typed Esc key never
//! reached a raw reader such as Plink. The raw read waits for input itself and returns that
//! key as ESC; `ReadConsoleInput` readers and cooked line reads still see conhost's behaviour.

/// Bytes the native read may touch for one unit.
pub const SCRATCH: usize = 8;

/// The fields of a queued key event that decide whether conhost returns a character for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub down: bool,
    pub virtual_key: u16,
    pub character: u16,
    pub state: u32,
}

const VK_ESCAPE: u16 = 0x1b;
const VK_MENU: u16 = 0x12;
const ALT: u32 = 0x0001 | 0x0002;
const CTRL: u32 = 0x0004 | 0x0008;

/// How many queued events one peek looks at.
pub const PEEK: usize = 16;

/// The console a raw read runs against.
pub trait Console {
    /// One native read for a single unit (one byte narrow, one UTF-16 unit wide) into the
    /// start of `scratch`. Returns the bytes read. It may block when called first.
    /// Win7 conhost writes a stray byte past a wide read's count, so `scratch` has room to spare.
    ///
    /// # Errors
    /// The native read's error code.
    fn read_unit(&mut self, scratch: &mut [u8; SCRATCH]) -> Result<usize, u32>;
    /// Copy the first queued events, oldest first, without removing them. `None` in `events`
    /// stands for a non-key event. Returns how many were copied, or None when the peek fails.
    fn peek(&mut self, events: &mut [Option<Key>; PEEK]) -> Option<usize>;
    /// Remove the first `count` queued events. Returns whether it did.
    fn discard(&mut self, count: usize) -> bool;
    /// Block until the queue holds an event. Returns false when it can't wait.
    fn wait(&mut self) -> bool;
}

/// Whether conhost certainly returns a character for these queued events, in order.
/// Doubtful events end the scan: the read then returns early, which is always safe, while
/// counting an event conhost skips could block the caller.
/// `None` stands for a non-key event.
pub fn ready(events: impl IntoIterator<Item = Option<Key>>) -> bool {
    for event in events {
        let Some(key) = event else {
            return false;
        };
        // Key-ups and key-downs without a character never produce one in a raw read.
        if !key.down || key.character == 0 {
            continue;
        }
        return key.virtual_key != VK_ESCAPE
            && !matches!(key.character, 3 | 0x0a)
            && key.state & ALT == 0;
    }
    false
}

/// Whether conhost's raw read silently consumes this queued key: a key-up, except `VK_MENU`'s,
/// which can carry an Alt+numpad character.
#[must_use]
pub fn skip(key: Key) -> bool {
    !key.down && key.virtual_key != VK_MENU
}

/// What a raw read does with the head of the queue before its native read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// No character yet: drop this many leading events, which conhost's read skips too, and
    /// wait when there are none.
    Wait(usize),
    /// A typed Esc key behind this many skipped events.
    Escape(usize),
    /// A character, or an event whose outcome is doubtful: the native read handles it.
    Native,
}

/// Classify the head of the queue, oldest event first. `None` stands for a non-key event.
///
/// Win7 conhost drops every `VK_ESCAPE` key-down from raw reads, so the typed Esc key never
/// reaches `ReadFile` or `ReadConsole` readers (Plink, and through it a remote vim). The raw
/// read returns it as ESC itself. Only an Esc without Alt behind events conhost certainly
/// skips counts; anything doubtful stays with conhost. Injected text carries ESC as a plain
/// character, which conhost returns itself, so the two never double.
pub fn head(events: impl IntoIterator<Item = Option<Key>>) -> Head {
    let mut skipped = 0;
    for event in events {
        let Some(key) = event else {
            return Head::Native;
        };
        if key.down && key.virtual_key == VK_ESCAPE && key.state & ALT == 0 {
            return Head::Escape(skipped);
        }
        // Key-ups, Shift, Ctrl and plain keys without a character (arrows) never produce one.
        // Alt (numpad codes) and Ctrl chords (Ctrl+@ may be NUL) are doubtful.
        let modifier = matches!(key.virtual_key, 0x10 | 0x11 | 0x14 | 0xa0..=0xa3);
        let silent = key.down && key.character == 0 && (modifier || key.state & (ALT | CTRL) == 0);
        if !skip(key) && !silent {
            return Head::Native;
        }
        skipped += 1;
    }
    Head::Wait(skipped)
}

/// Fill `buffer` from a raw console read, `unit` bytes per character (1 narrow, 2 wide).
/// Returns the bytes read.
///
/// # Errors
/// The first native read's error; later errors end the read with what was already read.
pub fn read(console: &mut impl Console, buffer: &mut [u8], unit: usize) -> Result<usize, u32> {
    if let Some(slot) = buffer.get_mut(..unit)
        && escape(console)
    {
        let bytes = VK_ESCAPE.to_le_bytes();
        if let Some(bytes) = bytes.get(..unit) {
            slot.copy_from_slice(bytes);
            return Ok(unit);
        }
    }
    let mut total = 0;
    let mut scratch = [0_u8; SCRATCH];
    while let Some(slot) = buffer.get_mut(total..total + unit) {
        let count = match console.read_unit(&mut scratch) {
            Ok(count) => count.min(unit),
            Err(error) if total == 0 => return Err(error),
            Err(_) => break,
        };
        let (Some(slot), Some(bytes)) = (slot.get_mut(..count), scratch.get(..count)) else {
            break;
        };
        slot.copy_from_slice(bytes);
        total += count;
        if count == 0 {
            break;
        }
        // Only the first read may wait; stop before one that would.
        if !queued(console) {
            settle(console);
            break;
        }
    }
    Ok(total)
}

/// Wait for input outside conhost, so a typed Esc can't be dropped while the read waits, and
/// consume that Esc. Returns whether it did; otherwise the native read takes over.
fn escape(console: &mut impl Console) -> bool {
    let mut waited = false;
    loop {
        let mut events = [None; PEEK];
        let Some(events) = console
            .peek(&mut events)
            .and_then(|count| events.get(..count))
        else {
            return false;
        };
        let done = match head(events.iter().copied()) {
            Head::Native => return false,
            Head::Escape(skipped) => {
                let consumed = console.discard(skipped + 1);
                if consumed {
                    settle(console);
                }
                return consumed;
            }
            // A wake with nothing queued is unexpected; the native read must not spin on it.
            Head::Wait(0) if waited => return false,
            Head::Wait(0) => {
                waited = true;
                !console.wait()
            }
            Head::Wait(skipped) => {
                waited = false;
                !console.discard(skipped)
            }
        };
        if done {
            return false;
        }
    }
}

/// Whether the next native read returns at once with a character.
fn queued(console: &mut impl Console) -> bool {
    let mut events = [None; PEEK];
    console
        .peek(&mut events)
        .and_then(|count| events.get(..count))
        .is_some_and(|events| ready(events.iter().copied()))
}

/// Consume the key-ups behind the last character, as conhost's own read does, so a caller
/// waiting on the input handle doesn't wake for a lone key-up.
fn settle(console: &mut impl Console) {
    for _ in 0..64 {
        let mut events = [None; PEEK];
        let head = console.peek(&mut events).filter(|count| *count > 0);
        if !head
            .and(events.first().copied().flatten())
            .is_some_and(skip)
            || !console.discard(1)
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Console, Head, Key, PEEK, SCRATCH, head, read, ready, skip};
    use std::{collections::VecDeque, vec, vec::Vec};

    const VK_ESCAPE: u16 = 0x1b;

    fn key(character: u16) -> Key {
        Key {
            down: true,
            virtual_key: 0,
            character,
            state: 0,
        }
    }

    /// The typed Esc key as the agent queues it: win32-input-mode keeps `VK_ESCAPE`.
    fn escape(down: bool) -> Key {
        Key {
            down,
            virtual_key: VK_ESCAPE,
            character: 0x1b,
            state: 0,
        }
    }

    /// Win7 conhost's raw read, including the measured defect.
    struct Win7 {
        queue: VecDeque<Option<Key>>,
        /// Events that arrive while the reader waits.
        arrivals: VecDeque<Option<Key>>,
        /// `wait` returns without any arrival.
        spurious: bool,
        wide: bool,
        blocked: bool,
    }
    impl Win7 {
        fn new(text: &str, wide: bool) -> Self {
            let mut console = Self {
                queue: VecDeque::new(),
                arrivals: VecDeque::new(),
                spurious: false,
                wide,
                blocked: false,
            };
            console.push(text);
            console
        }
        /// Queue `text` as the agent injects it: plain characters, key-down and key-up.
        fn push(&mut self, text: &str) {
            for unit in text.encode_utf16() {
                self.queue.push_back(Some(key(unit)));
                self.queue.push_back(Some(Key {
                    down: false,
                    virtual_key: 0,
                    character: unit,
                    state: 0,
                }));
            }
        }
        fn deliverable(key: Option<Key>) -> Option<u16> {
            let key = key?;
            (key.down && key.character != 0 && key.virtual_key != VK_ESCAPE)
                .then_some(key.character)
        }
        fn take(&mut self) -> Option<u16> {
            while let Some(event) = self.queue.pop_front() {
                if let Some(character) = Self::deliverable(event) {
                    return Some(character);
                }
            }
            None
        }
        fn queued(&self) -> usize {
            self.queue
                .iter()
                .filter(|event| Self::deliverable(**event).is_some())
                .count()
        }
    }
    impl Console for Win7 {
        fn read_unit(&mut self, scratch: &mut [u8; SCRATCH]) -> Result<usize, u32> {
            let size = if self.wide { 2 } else { 1 };
            Ok(self.read_into(&mut scratch[..size]))
        }
        fn peek(&mut self, events: &mut [Option<Key>; PEEK]) -> Option<usize> {
            let count = self.queue.len().min(PEEK);
            for (slot, event) in events.iter_mut().zip(&self.queue) {
                *slot = *event;
            }
            Some(count)
        }
        fn discard(&mut self, count: usize) -> bool {
            if count > self.queue.len() {
                return false;
            }
            self.queue.drain(..count);
            true
        }
        fn wait(&mut self) -> bool {
            if self.spurious {
                return true;
            }
            if self.arrivals.is_empty() {
                self.blocked = true;
                return false;
            }
            self.queue.append(&mut self.arrivals);
            true
        }
    }
    impl Win7 {
        /// A native read with room for `unit.len()` bytes.
        fn read_into(&mut self, unit: &mut [u8]) -> usize {
            let size = if self.wide { 2 } else { 1 };
            let capacity = unit.len() / size;
            let mut queued = self.queued();
            if queued == 0 {
                // The read waits inside conhost, which drops whatever it can't return.
                self.queue.append(&mut self.arrivals);
                queued = self.queued();
                if queued == 0 {
                    self.queue.clear();
                    self.blocked = true;
                    return 0;
                }
            }
            let mut out: Vec<u16> = Vec::new();
            if capacity >= 2 && queued >= 2 {
                // The defect: unit 2 is garbage and the last queued character is lost.
                let first = self.take().unwrap_or(0);
                out.push(first);
                // Measured NUL with a large buffer; small buffers show a stale byte instead.
                out.push(0);
                for _ in 2..capacity.min(queued) {
                    out.push(self.take().unwrap_or(0));
                }
                if capacity >= queued {
                    let _ = self.take();
                }
            } else {
                for _ in 0..capacity.min(queued) {
                    out.push(self.take().unwrap_or(0));
                }
            }
            let mut written = 0;
            for character in out {
                let bytes = character.to_le_bytes();
                let bytes = if self.wide { &bytes[..] } else { &bytes[..1] };
                unit[written..written + bytes.len()].copy_from_slice(bytes);
                written += bytes.len();
            }
            written
        }
    }

    #[test]
    fn fake_reproduces_the_measured_win7_defect() {
        // Measured on Win7 SP1: one ReadFile with room for 200 bytes and abcdefgh queued.
        let mut console = Win7::new("abcdefgh", false);
        let mut buffer = [0_u8; 200];
        let count = console.read_into(&mut buffer);
        assert_eq!(&buffer[..count], b"a\0bcdefg");
    }

    #[test]
    fn raw_narrow_read_returns_queued_replies_verbatim() {
        let replies = "\x1b[?62;22c\x1bP>|Voyager7 0.0\x1b\\\x1b[1;1R";
        let mut console = Win7::new(replies, false);
        let mut buffer = [0_u8; 64];
        let count = read(&mut console, &mut buffer, 1);
        assert_eq!(count.map(|count| &buffer[..count]), Ok(replies.as_bytes()));
        assert!(!console.blocked);
        // Like conhost's own read, the trailing key-up is consumed: a caller waiting on the
        // input handle must not wake for it and then block in the next read.
        assert!(console.queue.is_empty());
    }

    #[test]
    fn raw_wide_read_returns_queued_text_verbatim() {
        let text = "abcdefgh";
        let mut console = Win7::new(text, true);
        let mut buffer = [0_u8; 64];
        let count = read(&mut console, &mut buffer, 2).unwrap_or(0);
        let units: Vec<u16> = buffer[..count]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(units, text.encode_utf16().collect::<Vec<_>>());
    }

    #[test]
    fn raw_read_stops_at_the_buffer_and_keeps_the_rest_queued() {
        let mut console = Win7::new("abcdef", false);
        let mut buffer = [0_u8; 4];
        assert_eq!(read(&mut console, &mut buffer, 1), Ok(4));
        assert_eq!(&buffer, b"abcd");
        // A full buffer stops right after the character, as conhost does.
        assert_eq!(console.queue.len(), 5);
        assert_eq!(read(&mut console, &mut buffer, 1), Ok(2));
        assert_eq!(&buffer[..2], b"ef");
    }

    #[test]
    fn single_character_reads_still_wait_once() {
        let mut console = Win7::new("", false);
        let mut buffer = [0_u8; 16];
        assert_eq!(read(&mut console, &mut buffer, 1), Ok(0));
        // The one native read is the caller's normal wait for input.
        assert!(console.blocked);
    }

    #[test]
    fn only_plain_key_ups_are_skipped() {
        let up = |virtual_key| Key {
            down: false,
            virtual_key,
            character: 0x61,
            state: 0,
        };
        assert!(skip(up(0x41)));
        assert!(skip(up(0)));
        assert!(!skip(up(0x12)));
        assert!(!skip(key(0x61)));
    }

    #[test]
    fn readiness_counts_only_characters_conhost_surely_returns() {
        let up = Some(Key {
            down: false,
            virtual_key: 0x41,
            character: 0x61,
            state: 0,
        });
        let escape = Some(Key {
            down: true,
            virtual_key: VK_ESCAPE,
            character: 0x1b,
            state: 0,
        });
        let alt = Some(Key {
            down: true,
            virtual_key: 0x61,
            character: 0x31,
            state: 2,
        });
        assert!(ready([Some(key(0x61))]));
        assert!(ready([up, Some(key(0x1b))]));
        assert!(!ready([]));
        assert!(!ready([up]));
        assert!(!ready([None]));
        // Conhost drops VK_ESCAPE key-downs in ReadFile; it may treat LF, ^C and Alt chords specially.
        assert!(!ready([escape]));
        assert!(!ready([Some(key(0x0a))]));
        assert!(!ready([Some(key(3))]));
        assert!(!ready([alt]));
        // A doubtful event ends the scan even when a plain character follows.
        assert!(!ready([escape, Some(key(0x61))]));
        assert!(!ready([None, Some(key(0x61))]));
    }

    /// Read once with room for `room` units and return what came back.
    fn read_units(console: &mut Win7, room: usize) -> Vec<u16> {
        let unit = if console.wide { 2 } else { 1 };
        let mut buffer = vec![0_u8; room * unit];
        let count = read(console, &mut buffer, unit).unwrap_or(0);
        buffer[..count]
            .chunks_exact(unit)
            .map(|bytes| u16::from_le_bytes([bytes[0], bytes.get(1).copied().unwrap_or(0)]))
            .collect()
    }

    #[test]
    fn typed_escape_reaches_a_waiting_raw_reader() {
        // Plink's input thread sits in ReadFile when the user presses Esc; conhost would drop it.
        for (wide, stale) in [(false, false), (true, false), (false, true)] {
            let mut console = Win7::new("", wide);
            if stale {
                // The previous key's key-up is still queued, as when the reader was busy.
                console.queue.push_back(Some(Key {
                    down: false,
                    virtual_key: 0x41,
                    character: 0x61,
                    state: 0,
                }));
            }
            console
                .arrivals
                .extend([Some(escape(true)), Some(escape(false))]);
            assert_eq!(read_units(&mut console, 64), [0x1b]);
            // The Esc key-up is consumed with it, so the caller doesn't wake for nothing.
            assert!(console.queue.is_empty());
        }
    }

    #[test]
    fn a_wake_without_input_falls_back_to_the_native_read() {
        let mut console = Win7::new("", false);
        console.spurious = true;
        assert_eq!(read_units(&mut console, 64), []);
        assert!(console.blocked);
    }

    #[test]
    fn typed_escape_already_queued_is_read_as_one_escape() {
        for room in [1, 64] {
            let mut console = Win7::new("", false);
            console.queue.extend([
                Some(Key {
                    down: false,
                    virtual_key: 0x41,
                    character: 0x61,
                    state: 0,
                }),
                Some(Key {
                    down: true,
                    virtual_key: 0x10,
                    character: 0,
                    state: 0x10,
                }),
                Some(escape(true)),
                Some(escape(false)),
            ]);
            assert_eq!(read_units(&mut console, room), [0x1b]);
            assert!(console.queue.is_empty());
            assert!(!console.blocked);
        }
    }

    #[test]
    fn typed_escape_follows_the_text_queued_before_it() {
        let mut console = Win7::new("ab", false);
        console
            .queue
            .extend([Some(escape(true)), Some(escape(false))]);
        console.push("c");
        assert_eq!(read_units(&mut console, 64), [0x61, 0x62]);
        assert_eq!(read_units(&mut console, 64), [0x1b]);
        assert_eq!(read_units(&mut console, 64), [0x63]);
    }

    #[test]
    fn typed_escape_and_injected_replies_do_not_double() {
        // The agent injects a reply's ESC as a plain character, which conhost returns itself.
        let mut console = Win7::new("", false);
        console
            .queue
            .extend([Some(escape(true)), Some(escape(false))]);
        console.push("\x1b[?62c");
        let mut read_back = read_units(&mut console, 64);
        read_back.extend(read_units(&mut console, 64));
        assert_eq!(
            read_back,
            "\x1b\x1b[?62c".encode_utf16().collect::<Vec<_>>()
        );
        assert!(console.queue.is_empty());
    }

    #[test]
    fn head_returns_only_an_unmodified_escape_and_leaves_doubt_native() {
        let plain = |down, virtual_key, character, state| {
            Some(Key {
                down,
                virtual_key,
                character,
                state,
            })
        };
        let shift = plain(true, 0x10, 0, 0x10);
        let up = plain(false, 0x41, 0x61, 0);
        let escape_down = Some(escape(true));
        assert_eq!(head([]), Head::Wait(0));
        assert_eq!(head([up, shift]), Head::Wait(2));
        assert_eq!(head([Some(escape(true))]), Head::Escape(0));
        assert_eq!(head([up, shift, Some(escape(true))]), Head::Escape(2));
        assert_eq!(head([Some(escape(false))]), Head::Wait(1));
        assert_eq!(head([Some(key(0x61)), Some(escape(true))]), Head::Native);
        // An injected ESC is a plain character that conhost returns itself.
        assert_eq!(head([Some(key(0x1b))]), Head::Native);
        // Alt chords, Alt+numpad and non-key events stay with conhost.
        assert_eq!(head([plain(true, VK_ESCAPE, 0x1b, 2)]), Head::Native);
        assert_eq!(
            head([plain(true, 0x61, 0, 2), Some(escape(true))]),
            Head::Native
        );
        assert_eq!(head([plain(false, 0x12, 0x31, 0)]), Head::Native);
        assert_eq!(head([plain(true, 0x12, 0, 2), escape_down]), Head::Native);
        let ctrl = plain(true, 0x11, 0, 8);
        assert_eq!(head([ctrl, escape_down]), Head::Escape(1));
        assert_eq!(
            head([ctrl, plain(true, 0x32, 0, 8), escape_down]),
            Head::Native
        );
        assert_eq!(head([None, Some(escape(true))]), Head::Native);
    }
}
