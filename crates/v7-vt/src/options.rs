use crate::{Error, Terminal, check, ffi};
#[derive(Debug, Default)]
pub struct Options {
    lines: Option<usize>,
    bytes: Option<usize>,
    cols: u16,
    rows: u16,
}
impl Options {
    /// # Errors
    /// Rejects malformed or unknown fixture options.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut options = Self::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let key = words.next().ok_or(Error(-1))?;
            let value = words
                .next()
                .ok_or(Error(-1))?
                .parse::<usize>()
                .map_err(|_| Error(-1))?;
            if words.next().is_some() {
                return Err(Error(-1));
            }
            match key {
                "scrollback-max-lines" => options.lines = Some(value),
                "scrollback-max-bytes" => options.bytes = Some(value),
                "resize-cols" => options.cols = dimension(value)?,
                "resize-rows" => options.rows = dimension(value)?,
                _ => return Err(Error(-1)),
            }
        }
        if (options.cols == 0) != (options.rows == 0) {
            return Err(Error(-1));
        }
        Ok(options)
    }
}
fn dimension(value: usize) -> Result<u16, Error> {
    let value = u16::try_from(value).map_err(|_| Error(-1))?;
    if value == 0 {
        return Err(Error(-1));
    }
    Ok(value)
}
impl Terminal {
    /// # Errors
    /// Returns errors setting scrollback limits.
    pub fn configure(&mut self, options: &Options) -> Result<(), Error> {
        for (key, value) in [(27, options.bytes), (28, options.lines)] {
            if let Some(value) = value {
                // SAFETY: Keys 27 and 28 both accept size_t pointers, consumed synchronously.
                unsafe {
                    check(ffi::ghostty_terminal_set(
                        self.raw,
                        key,
                        core::ptr::from_ref(&value).cast(),
                    ))?;
                }
            }
        }
        Ok(())
    }
    /// # Errors
    /// Returns errors from the requested final resize.
    pub fn finish(&mut self, options: &Options) -> Result<(), Error> {
        if options.cols > 0 {
            self.resize(options.cols, options.rows)?;
        }
        Ok(())
    }
}
