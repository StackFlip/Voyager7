//! Exact legacy `PSReadLine` pair compatibility; at most ten bytes of state.
const PAIR: &[u8] = b"\x1b[37m\x1b[40m";
const DEFAULTS: &[u8] = b"\x1b[39;49m";
#[derive(Debug, Default)]
pub struct LegacyColors {
    matched: usize,
    pub rewrites: u64,
}
impl LegacyColors {
    /// Consume one byte, returning at most ten bytes. Only a possible pair prefix waits.
    /// # Panics
    /// Panics if internal prefix state is corrupt.
    pub fn push(&mut self, byte: u8, output: &mut [u8; 10]) -> usize {
        assert!(self.matched < PAIR.len());
        let mut candidate = [0; 10];
        candidate
            .get_mut(..self.matched)
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(PAIR.get(..self.matched).unwrap_or_default());
        *candidate
            .get_mut(self.matched)
            .unwrap_or_else(|| unreachable!()) = byte;
        let length = self.matched + 1;
        let bytes = candidate.get(..length).unwrap_or_default();
        if bytes == PAIR {
            self.rewrites = self.rewrites.saturating_add(1);
            output
                .get_mut(..DEFAULTS.len())
                .unwrap_or_else(|| unreachable!())
                .copy_from_slice(DEFAULTS);
            self.matched = 0;
            return DEFAULTS.len();
        }
        // Find the longest suffix that could still begin the exact pair.
        self.matched = (0..=length)
            .rev()
            .find(|&n| PAIR.starts_with(bytes.get(length - n..).unwrap_or_default()))
            .unwrap_or(0);
        let count = length - self.matched;
        output
            .get_mut(..count)
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(bytes.get(..count).unwrap_or_default());
        count
    }
    /// Flush an incomplete pair at end of stream without changing its bytes.
    pub fn finish(&mut self, output: &mut [u8; 10]) -> usize {
        let count = self.matched;
        output
            .get_mut(..count)
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(PAIR.get(..count).unwrap_or_default());
        self.matched = 0;
        count
    }
}
