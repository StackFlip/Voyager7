//! Opt-in bounded transport capture. No storage or work is needed when absent.
extern crate alloc;
use alloc::string::String;
const CAPACITY: usize = 4096;
#[derive(Debug)]
pub struct Capture {
    bytes: [u8; CAPACITY],
    write: usize,
    count: usize,
    pub paused: bool,
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            bytes: [0; CAPACITY],
            write: 0,
            count: 0,
            paused: false,
        }
    }
}
impl Capture {
    pub fn push(&mut self, bytes: &[u8]) {
        if self.paused {
            return;
        }
        for byte in bytes.iter().rev().take(CAPACITY).rev() {
            if let Some(target) = self.bytes.get_mut(self.write) {
                *target = *byte;
            }
            self.write = (self.write + 1) % CAPACITY;
            self.count = (self.count + 1).min(CAPACITY);
        }
    }
    pub fn clear(&mut self) {
        self.count = 0;
        self.write = 0;
    }
    #[must_use]
    pub fn text(&self) -> String {
        use core::fmt::Write;
        let mut text = String::new();
        for index in 0..self.count {
            let byte = self
                .bytes
                .get((self.write + CAPACITY - self.count + index) % CAPACITY)
                .copied()
                .unwrap_or(0);
            if (32..127).contains(&byte) {
                text.push(char::from(byte));
            } else {
                let _ = write!(text, "\\x{byte:02x}");
            }
        }
        text
    }
}
