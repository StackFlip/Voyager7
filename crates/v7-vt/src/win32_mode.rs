//! Bounded observer for DECSET/DECRST 9001, absent from the pinned C mode API.
//! Strings are opaque, cancellation aborts CSI, RIS/DECSTR reset the mode.
// Independent protocol flags: current enabled state and three CSI parse facts.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Default)]
pub(crate) struct Mode {
    pub enabled: bool,
    state: u8,
    value: u32,
    private: bool,
    found: bool,
    invalid: bool,
}
impl Mode {
    pub fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.byte(byte);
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
