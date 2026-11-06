//! Bounded paste encoding using Ghostty's sanitizer and bracketed-paste encoding.
use crate::{Error, Terminal, check};
/// # Errors
/// Returns insufficient capacity or a Ghostty encoding error.
pub fn encode(terminal: &Terminal, text: &mut [u8], output: &mut [u8]) -> Result<usize, Error> {
    let mut written = 0;
    // SAFETY: Both exclusive slices live through the call; Ghostty checks capacity.
    unsafe {
        check(ghostty_paste_encode(
            text.as_mut_ptr(),
            text.len(),
            terminal.mode(2004),
            output.as_mut_ptr(),
            output.len(),
            &raw mut written,
        ))?;
    }
    Ok(written)
}
unsafe extern "C" {
    fn ghostty_paste_encode(
        text: *mut u8,
        len: usize,
        bracketed: bool,
        output: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
}
