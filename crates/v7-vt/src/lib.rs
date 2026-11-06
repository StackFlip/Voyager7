#![no_std]
//! Safe ownership of libghostty-vt terminals. Build the library explicitly before Cargo;
//! see README.md in this crate. Grid references never escape an immutable borrow.
extern crate alloc;
mod allocator;
mod dump;
mod ffi;
mod options;
pub mod render;
use alloc::string::String;
use core::{ffi::c_void, ptr};
pub use options::Options;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub i32);
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "VT error {}", self.0)
    }
}
impl core::error::Error for Error {}
fn check(code: i32) -> Result<(), Error> {
    if code == 0 { Ok(()) } else { Err(Error(code)) }
}

#[derive(Debug)]
pub struct Terminal {
    raw: *mut c_void,
    _allocator: alloc::boxed::Box<ffi::Allocator>,
}
impl Terminal {
    /// Create a terminal using Rust's global allocator.
    /// # Panics
    /// Panics if Ghostty violates its successful creation contract.
    /// # Errors
    /// Returns an error for invalid dimensions or allocation failure.
    pub fn new(cols: u16, rows: u16) -> Result<Self, Error> {
        if cols == 0 || rows == 0 {
            return Err(Error(-1));
        }
        let mut raw = ptr::null_mut();
        let allocator = alloc::boxed::Box::new(allocator::allocator());
        // SAFETY: Output is writable; the boxed allocator stays at its address through terminal destruction.
        unsafe {
            check(ffi::ghostty_terminal_new(
                core::ptr::from_ref(allocator.as_ref()),
                &raw mut raw,
                cols,
                rows,
            ))?;
        }
        assert!(!raw.is_null());
        Ok(Self {
            raw,
            _allocator: allocator,
        })
    }
    pub fn write(&mut self, bytes: &[u8]) {
        // SAFETY: The terminal is uniquely borrowed and the input lives through the call.
        unsafe {
            ffi::ghostty_terminal_vt_write(self.raw, bytes.as_ptr(), bytes.len());
        }
    }
    /// # Errors
    /// Returns an error for invalid dimensions or allocation failure.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), Error> {
        if cols == 0 || rows == 0 {
            return Err(Error(-1));
        }
        // SAFETY: The handle is live and uniquely borrowed; cell dimensions are fixed for replay.
        unsafe { check(ffi::ghostty_terminal_resize(self.raw, cols, rows, 8, 16)) }
    }
    /// Dump the deterministic corpus format. Allocates diagnostic output.
    /// # Errors
    /// Returns any error from reading the terminal state.
    pub fn dump(&self) -> Result<String, Error> {
        dump::dump(self)
    }
    // SAFETY contract: key must designate exactly T in the pinned public header.
    unsafe fn get<T>(&self, key: u32, value: &mut T) -> Result<(), Error> {
        // SAFETY: The caller matches the key and output type; the handle is live.
        unsafe {
            check(ffi::ghostty_terminal_get(
                self.raw,
                key,
                ptr::from_mut(value).cast(),
            ))
        }
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: This is the sole owning handle and no references escape it.
        unsafe {
            ffi::ghostty_terminal_free(self.raw);
        }
    }
}

pub mod key;
