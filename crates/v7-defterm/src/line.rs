//! A UTF-16 command line built into a caller-owned buffer.
//!
//! Quoting follows Microsoft's "Parsing C++ command-line arguments" rules,
//! which `CommandLineToArgvW` and the CRT apply: an argument goes in double
//! quotes, a run of backslashes before a quote (or the closing quote) is
//! doubled, and an embedded quote becomes `\"`.

#[derive(Debug)]
pub struct Line<'a> {
    output: &'a mut [u16],
    length: usize,
}

impl<'a> Line<'a> {
    pub fn new(output: &'a mut [u16]) -> Self {
        Self { output, length: 0 }
    }
    /// Append one unit; `None` when full.
    pub fn unit(&mut self, unit: u16) -> Option<()> {
        *self.output.get_mut(self.length)? = unit;
        self.length += 1;
        Some(())
    }
    pub fn units(&mut self, units: &[u16]) -> Option<()> {
        units.iter().try_for_each(|&u| self.unit(u))
    }
    pub fn ascii(&mut self, text: &[u8]) -> Option<()> {
        text.iter().try_for_each(|&b| self.unit(u16::from(b)))
    }
    /// Append `argument` as one quoted argument.
    pub fn quoted(&mut self, argument: &[u16]) -> Option<()> {
        let quote = u16::from(b'"');
        let backslash = u16::from(b'\\');
        self.unit(quote)?;
        let mut slashes = 0_usize;
        for &unit in argument {
            if unit == backslash {
                slashes += 1;
                continue;
            }
            let repeat = if unit == quote {
                slashes * 2 + 1
            } else {
                slashes
            };
            (0..repeat).try_for_each(|_| self.unit(backslash))?;
            slashes = 0;
            self.unit(unit)?;
        }
        (0..slashes * 2).try_for_each(|_| self.unit(backslash))?;
        self.unit(quote)
    }
    /// Terminate with a NUL; the length including it.
    #[must_use]
    pub fn finish(mut self) -> Option<usize> {
        self.unit(0)?;
        Some(self.length)
    }
}
