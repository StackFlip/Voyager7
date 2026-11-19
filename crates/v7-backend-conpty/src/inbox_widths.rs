//! Inbox conhost column compatibility for the Windows 10 system `ConPTY`.
//!
//! The inbox conhost (Windows 10, builds before 22000) stores every UTF-16 scalar in its own
//! cell, combining marks, variation selectors and joiners included, and re-renders that buffer
//! as VT on the assumption that each emitted scalar advances the terminal by its cell count.
//! libghostty-vt attaches zero-width scalars to the previous cell instead, so after
//! `e U+0301` conhost's later relative moves and contiguous runs land one column left.
//! This filter appends blank cells after a scalar that conhost gives more cells than
//! libghostty-vt, keeping the grid column-for-column with conhost's buffer.
//! A mark that follows a cursor motion would attach to an unrelated cell, so it becomes blanks.
//! A scalar conhost gives fewer cells (U+2B50, or a narrow supplementary emoji that conhost
//! follows with its own blank filler) absorbs the blank emitted right after it, SGR aside.
//! Escape sequences and string payloads pass through unchanged. At most four bytes of state.

/// Conhost double-width scalars on Windows 10 19045, measured by writing each scalar after
/// `a` with `WriteConsoleW` inside the inbox pseudoconsole and reading the advance and the
/// leading-byte flag back. Supplementary scalars outside these ranges take one narrow cell
/// plus a blank filler cell that conhost emits itself.
const CONHOST_WIDE: &[(u32, u32)] = &[
    (0x1100, 0x115F),
    (0x2329, 0x232A),
    (0x2E80, 0x303E),
    (0x3041, 0x3096),
    (0x3099, 0x30FF),
    (0x3105, 0x312E),
    (0x3131, 0x318E),
    (0x3190, 0x3247),
    (0x3250, 0x4DBF),
    (0x4E00, 0xA4C6),
    (0xA960, 0xA97C),
    (0xAC00, 0xD7A3),
    (0xF900, 0xFAFF),
    (0xFE10, 0xFE1F),
    (0xFE30, 0xFE6B),
    (0xFF01, 0xFF60),
    (0xFFE0, 0xFFE6),
    (0x16FE0, 0x16FE1),
    (0x17000, 0x187EC),
    (0x18800, 0x18AF2),
    (0x1B000, 0x1B11E),
    (0x1B170, 0x1B2FB),
    (0x1F004, 0x1F004),
    (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F200, 0x1F202),
    (0x1F210, 0x1F23B),
    (0x1F240, 0x1F248),
    (0x1F250, 0x1F251),
    (0x1F260, 0x1F265),
    (0x1F300, 0x1F320),
    (0x1F32D, 0x1F335),
    (0x1F337, 0x1F37C),
    (0x1F37E, 0x1F393),
    (0x1F3A0, 0x1F3CA),
    (0x1F3CF, 0x1F3D3),
    (0x1F3E0, 0x1F3F0),
    (0x1F3F4, 0x1F3F4),
    (0x1F3F8, 0x1F43E),
    (0x1F440, 0x1F440),
    (0x1F442, 0x1F4FC),
    (0x1F4FF, 0x1F53D),
    (0x1F54B, 0x1F54E),
    (0x1F550, 0x1F567),
    (0x1F57A, 0x1F57A),
    (0x1F595, 0x1F596),
    (0x1F5A4, 0x1F5A4),
    (0x1F5FB, 0x1F64F),
    (0x1F680, 0x1F6C5),
    (0x1F6CC, 0x1F6CC),
    (0x1F6D0, 0x1F6D2),
    (0x1F6EB, 0x1F6EC),
    (0x1F6F4, 0x1F6F8),
    (0x1F910, 0x1F93E),
    (0x1F940, 0x1F94C),
    (0x1F950, 0x1F96B),
    (0x1F980, 0x1F997),
    (0x1F9C0, 0x1F9C0),
    (0x1F9D0, 0x1F9E6),
    (0x20000, 0x2FFFD),
    (0x30000, 0x3FFFD),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Utf8,
    Escape,
    Intermediate,
    Csi { sgr: bool },
    Text,
    TextEscape,
}

#[derive(Debug)]
pub struct InboxWidths {
    width: fn(char) -> u8,
    state: State,
    pending: [u8; 4],
    have: usize,
    need: usize,
    after_text: bool,
    debt: u8,
}

/// Cells conhost renders `point` into, from the measured table.
fn conhost_cells(point: char) -> u8 {
    let point = u32::from(point);
    let wide = CONHOST_WIDE
        .binary_search_by(|&(start, end)| {
            if end < point {
                core::cmp::Ordering::Less
            } else if start > point {
                core::cmp::Ordering::Greater
            } else {
                core::cmp::Ordering::Equal
            }
        })
        .is_ok();
    if wide { 2 } else { 1 }
}

impl InboxWidths {
    /// Bytes one `push` or `finish` can return.
    pub const MAX_OUTPUT: usize = 10;

    /// `width` is the terminal's printing width for a scalar above U+00FF.
    #[must_use]
    pub const fn new(width: fn(char) -> u8) -> Self {
        Self {
            width,
            state: State::Ground,
            pending: [0; 4],
            have: 0,
            need: 0,
            after_text: false,
            debt: 0,
        }
    }

    /// Consume one byte, returning at most [`Self::MAX_OUTPUT`] bytes.
    pub fn push(&mut self, byte: u8, output: &mut [u8; Self::MAX_OUTPUT]) -> usize {
        let mut count = 0;
        if self.state == State::Utf8 {
            if byte & 0xC0 == 0x80 {
                self.store(byte);
                if self.have == self.need {
                    return self.scalar(output);
                }
                return 0;
            }
            count = self.flush(output);
            self.state = State::Ground;
        }
        count + self.step(byte, output.get_mut(count..).unwrap_or_default())
    }

    /// Flush an incomplete UTF-8 sequence at end of stream without changing its bytes.
    pub fn finish(&mut self, output: &mut [u8; Self::MAX_OUTPUT]) -> usize {
        if self.state != State::Utf8 {
            return 0;
        }
        self.state = State::Ground;
        self.flush(output)
    }

    fn store(&mut self, byte: u8) {
        if let Some(slot) = self.pending.get_mut(self.have) {
            *slot = byte;
            self.have += 1;
        }
    }

    fn flush(&mut self, output: &mut [u8]) -> usize {
        let count = self.have;
        copy(output, 0, self.pending.get(..count).unwrap_or_default());
        self.have = 0;
        self.after_text = false;
        self.debt = 0;
        count
    }

    fn scalar(&mut self, output: &mut [u8; Self::MAX_OUTPUT]) -> usize {
        self.state = State::Ground;
        let bytes = self.pending.get(..self.have).unwrap_or_default();
        let Some(point) = core::str::from_utf8(bytes)
            .ok()
            .and_then(|text| text.chars().next())
        else {
            return self.flush(output);
        };
        let printed = if point <= '\u{FF}' {
            1
        } else {
            (self.width)(point)
        };
        let cells = conhost_cells(point);
        let debt = core::mem::take(&mut self.debt);
        let mut pad = cells.saturating_sub(printed);
        if printed == 0 {
            // A zero-width scalar continues the cluster, so it can settle what that owes.
            let settled = pad.min(debt);
            pad -= settled;
            self.debt = debt - settled;
        } else {
            self.debt = printed.saturating_sub(cells);
        }
        let mut count = 0;
        if printed != 0 || self.after_text {
            count = copy(output, 0, bytes);
        }
        for _ in 0..pad {
            count = copy(output, count, b" ");
        }
        self.have = 0;
        self.after_text = true;
        count
    }

    fn step(&mut self, byte: u8, output: &mut [u8]) -> usize {
        match self.state {
            State::Ground | State::Utf8 => return self.ground(byte, output),
            State::Escape => match byte {
                b'[' => self.state = State::Csi { sgr: true },
                b']' | b'P' | b'X' | b'^' | b'_' => self.state = State::Text,
                0x20..=0x2F => self.state = State::Intermediate,
                0x1B => {}
                0x00..=0x1F => self.control(byte),
                _ => self.end_sequence(),
            },
            State::Intermediate => match byte {
                0x20..=0x2F => {}
                0x1B => self.state = State::Escape,
                0x00..=0x1F => self.control(byte),
                _ => self.end_sequence(),
            },
            // Parameter bytes 0x30..=0x3B and anything unexpected leave the state alone.
            State::Csi { sgr } => match byte {
                0x3C..=0x3F | 0x20..=0x2F => self.state = State::Csi { sgr: false },
                0x40..=0x7E => {
                    let keep = sgr && byte == b'm';
                    let (after_text, debt) = (self.after_text, self.debt);
                    self.end_sequence();
                    if keep {
                        (self.after_text, self.debt) = (after_text, debt);
                    }
                }
                0x1B => self.state = State::Escape,
                0x00..=0x1F => self.control(byte),
                _ => {}
            },
            State::Text => match byte {
                0x07 | 0x18 | 0x1A => self.end_sequence(),
                0x1B => self.state = State::TextEscape,
                _ => {}
            },
            State::TextEscape => {
                if byte == b'\\' {
                    self.end_sequence();
                } else {
                    self.state = State::Escape;
                    return self.step(byte, output);
                }
            }
        }
        copy(output, 0, &[byte])
    }

    fn ground(&mut self, byte: u8, output: &mut [u8]) -> usize {
        match byte {
            0x1B => self.state = State::Escape,
            b' ' if self.debt != 0 => {
                self.debt -= 1;
                self.after_text = true;
                return 0;
            }
            0x20..=0x7E => {
                self.after_text = true;
                self.debt = 0;
            }
            0xC2..=0xF4 => {
                self.state = State::Utf8;
                self.need = match byte {
                    0xC2..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    _ => 4,
                };
                self.store(byte);
                return 0;
            }
            _ => {
                self.after_text = false;
                self.debt = 0;
            }
        }
        copy(output, 0, &[byte])
    }

    /// C0 inside a sequence: CAN and SUB cancel it; others execute in place.
    fn control(&mut self, byte: u8) {
        if matches!(byte, 0x18 | 0x1A) {
            self.state = State::Ground;
        }
        self.after_text = false;
        self.debt = 0;
    }

    fn end_sequence(&mut self) {
        self.state = State::Ground;
        self.after_text = false;
        self.debt = 0;
    }
}

fn copy(output: &mut [u8], at: usize, bytes: &[u8]) -> usize {
    let end = at + bytes.len();
    if let Some(target) = output.get_mut(at..end) {
        target.copy_from_slice(bytes);
    }
    end
}
