//! Raw console reads (no `ENABLE_LINE_INPUT`) one unit at a time.
//!
//! Win7 conhost mangles a raw `ReadFile`, `ReadConsoleA` or `ReadConsoleW` that finds two or
//! more characters already queued: the second unit is garbage and the last character is lost
//! (measured: `abcdefgh` reads back as `a\0bcdefg`). A read that has to wait, or that has room
//! for one unit, is exact. Reading one unit per native call therefore returns the bytes verbatim.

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

/// The console a raw read runs against.
pub trait Console {
    /// One native read for a single unit (one byte narrow, one UTF-16 unit wide) into the
    /// start of `scratch`. Returns the bytes read. It may block when called first.
    /// Win7 conhost writes a stray byte past a wide read's count, so `scratch` has room to spare.
    ///
    /// # Errors
    /// The native read's error code.
    fn read_unit(&mut self, scratch: &mut [u8; SCRATCH]) -> Result<usize, u32>;
    /// Whether another read would return at once instead of blocking.
    fn ready(&mut self) -> bool;
    /// Drop the first queued event if it is a key-up conhost's read skips. Returns whether it did.
    fn skip_key_up(&mut self) -> bool;
}

/// Whether conhost certainly returns a character for these queued events, in order.
/// Doubtful events end the scan: the read then returns early, which is always safe, while
/// counting an event conhost skips could block the caller.
/// `None` stands for a non-key event.
pub fn ready(events: impl IntoIterator<Item = Option<Key>>) -> bool {
    const VK_ESCAPE: u16 = 0x1b;
    const ALT: u32 = 0x0001 | 0x0002;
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
    const VK_MENU: u16 = 0x12;
    !key.down && key.virtual_key != VK_MENU
}

/// Fill `buffer` from a raw console read, `unit` bytes per character (1 narrow, 2 wide).
/// Returns the bytes read.
///
/// # Errors
/// The first native read's error; later errors end the read with what was already read.
pub fn read(console: &mut impl Console, buffer: &mut [u8], unit: usize) -> Result<usize, u32> {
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
        if !console.ready() {
            // Conhost's own read consumes the skipped events behind the last character, so a
            // caller waiting on the input handle doesn't wake for a lone key-up.
            for _ in 0..64 {
                if !console.skip_key_up() {
                    break;
                }
            }
            break;
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::{Console, Key, SCRATCH, read, ready, skip};
    use std::{collections::VecDeque, vec::Vec};

    const VK_ESCAPE: u16 = 0x1b;

    fn key(character: u16) -> Key {
        Key {
            down: true,
            virtual_key: 0,
            character,
            state: 0,
        }
    }

    /// Win7 conhost's raw read, including the measured defect.
    struct Win7 {
        queue: VecDeque<Option<Key>>,
        wide: bool,
        blocked: bool,
    }
    impl Win7 {
        fn new(text: &str, wide: bool) -> Self {
            let mut queue = VecDeque::new();
            for unit in text.encode_utf16() {
                queue.push_back(Some(key(unit)));
                queue.push_back(Some(Key {
                    down: false,
                    virtual_key: 0,
                    character: unit,
                    state: 0,
                }));
            }
            Self {
                queue,
                wide,
                blocked: false,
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
        fn ready(&mut self) -> bool {
            ready(self.queue.iter().copied())
        }
        fn skip_key_up(&mut self) -> bool {
            let skip = matches!(self.queue.front(), Some(Some(key)) if skip(*key));
            if skip {
                self.queue.pop_front();
            }
            skip
        }
    }
    impl Win7 {
        /// A native read with room for `unit.len()` bytes.
        fn read_into(&mut self, unit: &mut [u8]) -> usize {
            let size = if self.wide { 2 } else { 1 };
            let capacity = unit.len() / size;
            let queued = self.queued();
            if queued == 0 {
                self.blocked = true;
                return 0;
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
}
