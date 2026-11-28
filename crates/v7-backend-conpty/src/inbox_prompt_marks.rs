//! Drops `OSC 133` semantic-prompt marks from inbox `ConPTY` output.
//!
//! Inbox conhost does not parse `OSC 133`; it forwards the string as soon as the
//! application writes it, ahead of the frame that draws the surrounding text. The
//! marks therefore land wherever the terminal cursor was left by the previous frame.
//! `OSC 133;A` performs a fresh-line there, and conhost's next frame continues with
//! relative moves (`CR`, `CR LF`), so every Nushell repaint moved one row down.
//! Marks that cannot be placed are dropped; at most six bytes of state.
//!
//! `C` (the command starts) and `D` (it ended, with its exit code) pass: they
//! move nothing, and command-finish notifications time them.
const PREFIX: &[u8] = b"\x1b]133;";
#[derive(Debug, Default)]
pub struct InboxPromptMarks {
    matched: usize,
    /// The prefix matched; the next byte says which mark it is.
    kind: bool,
    dropping: bool,
    escape: bool,
    pub dropped: u64,
}
impl InboxPromptMarks {
    /// Consume one byte, returning at most six bytes. Only a possible mark prefix waits.
    /// # Panics
    /// Panics if internal prefix state is corrupt.
    pub fn push(&mut self, byte: u8, output: &mut [u8; 10]) -> usize {
        if self.kind {
            self.kind = false;
            if matches!(byte, b'C' | b'D') {
                let (prefix, rest) = output.split_at_mut(PREFIX.len());
                prefix.copy_from_slice(PREFIX);
                *rest.first_mut().unwrap_or_else(|| unreachable!()) = byte;
                return PREFIX.len() + 1;
            }
            self.dropped = self.dropped.saturating_add(1);
            self.dropping = true;
        }
        if self.dropping {
            if self.escape {
                self.escape = false;
                self.dropping = false;
                if byte == b'\\' {
                    return 0;
                }
                // ESC without `\` ends the string and begins the next sequence.
                self.matched = 1;
                return self.prefix(byte, output);
            }
            match byte {
                0x1b => self.escape = true,
                // BEL terminates; CAN and SUB abort the string in the VT parser.
                0x07 | 0x18 | 0x1a => self.dropping = false,
                _ => {}
            }
            return 0;
        }
        self.prefix(byte, output)
    }
    fn prefix(&mut self, byte: u8, output: &mut [u8; 10]) -> usize {
        assert!(self.matched < PREFIX.len());
        if self.matched == 1 && byte == 0x1b {
            // The VT parser restarts on a second ESC, so the held one is inert. Emitting
            // it would pair it with whatever follows a dropped mark.
            return 0;
        }
        let mut candidate = [0; 10];
        candidate
            .get_mut(..self.matched)
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(PREFIX.get(..self.matched).unwrap_or_default());
        *candidate
            .get_mut(self.matched)
            .unwrap_or_else(|| unreachable!()) = byte;
        let length = self.matched + 1;
        let bytes = candidate.get(..length).unwrap_or_default();
        if bytes == PREFIX {
            self.kind = true;
            self.matched = 0;
            return 0;
        }
        // Keep the longest suffix that could still begin a mark.
        self.matched = (0..=length)
            .rev()
            .find(|&n| PREFIX.starts_with(bytes.get(length - n..).unwrap_or_default()))
            .unwrap_or(0);
        let count = length - self.matched;
        output
            .get_mut(..count)
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(bytes.get(..count).unwrap_or_default());
        count
    }
    /// Flush an incomplete prefix at end of stream without changing its bytes.
    pub fn finish(&mut self, output: &mut [u8; 10]) -> usize {
        if core::mem::take(&mut self.kind) {
            output
                .get_mut(..PREFIX.len())
                .unwrap_or_else(|| unreachable!())
                .copy_from_slice(PREFIX);
            return PREFIX.len();
        }
        let count = self.matched;
        output
            .get_mut(..count)
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(PREFIX.get(..count).unwrap_or_default());
        self.matched = 0;
        count
    }
}
