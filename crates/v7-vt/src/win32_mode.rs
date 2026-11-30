//! Bounded observer for DECSET/DECRST 9001, absent from the pinned C mode API.
//! Strings are opaque, cancellation aborts CSI, RIS/DECSTR reset the mode.
// Independent protocol flags: current enabled state and three CSI parse facts.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(crate) struct Mode {
    pub enabled: bool,
    state: u8,
    value: u32,
    private: bool,
    found: bool,
    invalid: bool,
}
impl Mode {
    pub fn write(&mut self, mut bytes: &[u8]) {
        loop {
            // In ground state only ESC changes anything (CAN/SUB reset to
            // ground), so skip straight to the next ESC.
            if self.state == 0 {
                let Some(start) = bytes.iter().position(|&byte| byte == 27) else {
                    return;
                };
                bytes = bytes.get(start..).unwrap_or_default();
            }
            let Some((&byte, rest)) = bytes.split_first() else {
                return;
            };
            self.byte(byte);
            bytes = rest;
        }
    }
    fn byte(&mut self, byte: u8) {
        if byte == 0x18 || byte == 0x1a {
            self.state = 0;
            return;
        }
        match self.state {
            3 | 6 => match byte {
                7 if self.state == 3 => self.state = 0,
                27 => self.state += 1,
                _ => {}
            },
            4 | 7 => self.state = if byte == b'\\' { 0 } else { self.state - 1 },
            _ if byte == 27 => self.state = 1,
            1 => {
                self.state = match byte {
                    b'[' => {
                        self.value = 0;
                        self.private = false;
                        self.found = false;
                        self.invalid = false;
                        2
                    }
                    b']' => 3,
                    b'P' | b'X' | b'^' | b'_' => 6,
                    b'c' => {
                        self.enabled = false;
                        0
                    }
                    _ => 0,
                };
            }
            5 => {
                if byte == b'p' {
                    self.enabled = false;
                }
                self.state = 0;
            }
            2 => self.csi(byte),
            _ => {}
        }
    }
    fn csi(&mut self, byte: u8) {
        match byte {
            b'?' if self.value == 0 && !self.private && !self.found => self.private = true,
            b'0'..=b'9' => {
                self.value = self
                    .value
                    .saturating_mul(10)
                    .saturating_add(u32::from(byte - b'0'));
            }
            b';' => {
                self.found |= self.value == 9001;
                self.value = 0;
            }
            b'!' if !self.private && self.value == 0 => self.state = 5,
            0x40..=0x7e => {
                if self.private && !self.invalid && (self.found || self.value == 9001) {
                    match byte {
                        b'h' => self.enabled = true,
                        b'l' => self.enabled = false,
                        _ => {}
                    }
                }
                self.state = 0;
            }
            0..=0x1f => {}
            _ => self.invalid = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Mode;
    use alloc::vec::Vec;
    /// The observer before the ground-state skip: every byte, one at a time.
    fn bytewise(mode: &mut Mode, bytes: &[u8]) {
        for &byte in bytes {
            mode.byte(byte);
        }
    }
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            usize::try_from(self.next() % n as u64).unwrap_or(0)
        }
    }
    /// Bytes that move the observer, mixed with plain text and UTF-8.
    const ALPHABET: &[u8] =
        b"\x1b\x1b\x1b[[[??9900011;;hhllpp!c]PX^_\\\x07\x18\x1a\r\n Aaz~\x7f\x80\xc3\xa9\x9b@";
    const SEQUENCES: &[&[u8]] = &[
        b"\x1b[?9001h",
        b"\x1b[?9001l",
        b"\x1b[?1;9001h",
        b"\x1b[?9001;25l",
        b"\x1b[!p",
        b"\x1bc",
        b"\x1b]0;title\x07",
        b"\x1b]2;t\x1b\\",
        b"\x1bP+q\x1b[?9001h\x1b\\",
        b"\x1b_G\x1b\x1b\\",
        b"\x1b[?90\x1801h",
        b"\x1b[1;31mred\x1b[0m",
        b"plain ascii text that never escapes ",
    ];
    #[test]
    fn ground_skip_matches_bytewise_observer_across_random_chunks() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for round in 0..2000 {
            let mut stream = Vec::new();
            for _ in 0..rng.below(64) {
                if rng.below(3) == 0 {
                    stream.extend_from_slice(SEQUENCES[rng.below(SEQUENCES.len())]);
                } else {
                    for _ in 0..rng.below(24) {
                        stream.push(ALPHABET[rng.below(ALPHABET.len())]);
                    }
                }
            }
            let mut old = Mode::default();
            let mut new = Mode::default();
            let mut rest = stream.as_slice();
            while !rest.is_empty() {
                // Chunks of 0..=16 bytes split sequences at every offset.
                let (chunk, tail) = rest.split_at(rng.below(17).min(rest.len()));
                bytewise(&mut old, chunk);
                new.write(chunk);
                assert_eq!(old, new, "round {round} after {chunk:?}");
                rest = tail;
            }
        }
    }
    #[test]
    fn ground_skip_matches_every_split_of_a_mode_sequence() {
        let stream = b"ab\x1b]0;x\x1b\\cd\x1b[?9001hef\x18\x1b[?9001;1lgh\x1b[?9001h";
        for split in 0..=stream.len() {
            let (head, tail) = stream.split_at(split);
            let mut old = Mode::default();
            let mut new = Mode::default();
            bytewise(&mut old, head);
            new.write(head);
            assert_eq!(old, new);
            bytewise(&mut old, tail);
            new.write(tail);
            assert_eq!(old, new);
            assert!(new.enabled);
        }
    }
}
