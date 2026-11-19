//! Inbox `ConPTY` output filters, chained: prompt marks are dropped first, then cell
//! widths are matched to conhost's.
use crate::inbox_prompt_marks::InboxPromptMarks;
use crate::inbox_widths::InboxWidths;

#[derive(Debug)]
pub struct InboxOutput {
    marks: InboxPromptMarks,
    widths: Option<InboxWidths>,
}

impl InboxOutput {
    /// Bytes one `push` or `finish` can return: every mark byte may expand in widths.
    pub const MAX_OUTPUT: usize = 10 * InboxWidths::MAX_OUTPUT;

    #[must_use]
    pub fn new(widths: Option<InboxWidths>) -> Self {
        Self {
            marks: InboxPromptMarks::default(),
            widths,
        }
    }

    /// Consume one byte, returning at most [`Self::MAX_OUTPUT`] bytes.
    pub fn push(&mut self, byte: u8, output: &mut [u8; Self::MAX_OUTPUT]) -> usize {
        let mut staged = [0; 10];
        let count = self.marks.push(byte, &mut staged);
        self.widen(staged.get(..count).unwrap_or_default(), output, 0)
    }

    /// Flush both filters at end of stream; returns 0 once nothing is held.
    pub fn finish(&mut self, output: &mut [u8; Self::MAX_OUTPUT]) -> usize {
        let mut staged = [0; 10];
        let count = self.marks.finish(&mut staged);
        let written = self.widen(staged.get(..count).unwrap_or_default(), output, 0);
        match &mut self.widths {
            Some(widths) => {
                let mut tail = [0; InboxWidths::MAX_OUTPUT];
                let extra = widths.finish(&mut tail);
                copy(output, written, tail.get(..extra).unwrap_or_default())
            }
            None => written,
        }
    }

    fn widen(&mut self, bytes: &[u8], output: &mut [u8], mut written: usize) -> usize {
        for &byte in bytes {
            written = match &mut self.widths {
                Some(widths) => {
                    let mut part = [0; InboxWidths::MAX_OUTPUT];
                    let count = widths.push(byte, &mut part);
                    copy(output, written, part.get(..count).unwrap_or_default())
                }
                None => copy(output, written, &[byte]),
            };
        }
        written
    }
}

fn copy(output: &mut [u8], at: usize, bytes: &[u8]) -> usize {
    let end = at + bytes.len();
    if let Some(target) = output.get_mut(at..end) {
        target.copy_from_slice(bytes);
    }
    end
}
