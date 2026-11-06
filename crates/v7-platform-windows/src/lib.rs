#![no_std]

#[cfg(windows)]
mod heap;
#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod window;

#[cfg(test)]
extern crate std;

#[cfg(any(windows, test))]
mod command_line;
