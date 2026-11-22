//! Bounded hook/listener protocol. Windows resources are owned by the agent.
#![no_std]
#[cfg(test)]
extern crate std;

#[cfg(windows)]
pub mod injector;
pub mod protocol;
pub mod state;
pub mod text;

#[cfg(windows)]
pub mod transport;

#[cfg(windows)]
pub mod security;

#[cfg(windows)]
pub mod session;

#[cfg(windows)]
mod system_library;

pub mod console_window;
pub mod device;
pub mod imports;
pub mod initialization;
pub mod modes;
pub mod observation;
pub mod originals;

#[cfg(windows)]
mod shared_lock;

pub mod legacy;

pub mod perf;
pub mod raw_read;
pub mod shell;
#[cfg(target_arch = "x86_64")]
pub mod slot;
pub mod wait_set;
