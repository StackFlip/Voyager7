//! One-line records for `%LOCALAPPDATA%\Voyager7\voyager7.log`: panics and
//! errors that end the app or a tab's console agent, which would otherwise
//! leave no trace the owner can find.

/// File name beside the state file and font cache.
pub const FILE: &str = "voyager7.log";
/// A log larger than this starts over.
pub const LIMIT_BYTES: u64 = 1 << 20;

/// A fixed-size line, built without allocating (it is written from the panic
/// handler). Writing never fails; text past the end is dropped.
#[derive(Debug)]
pub struct Line {
    bytes: [u8; 512],
    length: usize,
}
impl Line {
    /// `YYYY-MM-DD HH:MM:SS [process] `, from local `[year, month, day, hour,
    /// minute, second]`.
    #[must_use]
    pub fn new(time: [u16; 6], process: u32) -> Self {
        use core::fmt::Write;
        let mut line = Self {
            bytes: [0; 512],
            length: 0,
        };
        let [year, month, day, hour, minute, second] = time;
        let _ = write!(
            line,
            "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} [{process}] "
        );
        line
    }
    /// The line with its CRLF ending.
    #[must_use]
    pub fn finish(&mut self) -> &[u8] {
        let end = self.length.min(self.bytes.len() - 2);
        if let Some(tail) = self.bytes.get_mut(end..end + 2) {
            tail.copy_from_slice(b"\r\n");
        }
        self.bytes.get(..end + 2).unwrap_or_default()
    }
}
impl core::fmt::Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        // Two bytes stay free for the line ending.
        let room = self.bytes.len() - 2 - self.length;
        let mut take = text.len().min(room);
        while !text.is_char_boundary(take) {
            take -= 1;
        }
        if let (Some(target), Some(source)) = (
            self.bytes.get_mut(self.length..self.length + take),
            text.as_bytes().get(..take),
        ) {
            target.copy_from_slice(source);
            self.length += take;
        }
        Ok(())
    }
}
