#![no_std]

#[cfg(windows)]
mod heap;
#[cfg(windows)]
mod input;
#[cfg(any(windows, all(test, target_arch = "x86_64")))]
mod memory;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod window;
#[cfg(windows)]
pub use input::clipboard;

#[cfg(test)]
extern crate std;

#[cfg(any(windows, test))]
mod command_line;

extern crate alloc;
#[cfg(windows)]
mod files;
#[cfg(windows)]
pub use files::{Trace, read_file, write_file};
#[cfg(windows)]
pub use heap::{allocation_bytes, allocation_count};
#[cfg(windows)]
pub use runtime::{arguments, debug, exit, pause_ms, shell};
#[cfg(windows)]
pub use window::{Events, Window, system_dpi};
#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod diagnostics;
#[cfg(windows)]
pub fn smoke_check() {
    heap::smoke_check();
    memory::smoke_check();
}

/// Own the raw OS entry while the supplied safe application function owns policy.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        extern "system" fn mainCRTStartup() -> ! {
            $crate::exit($main())
        }
    };
}

#[cfg(windows)]
pub mod fonts;

#[cfg(windows)]
mod mouse;
#[cfg(windows)]
pub use input::confirm_paste;
#[cfg(windows)]
pub use input::set_clipboard;
#[cfg(windows)]
pub use mouse::{Mouse, double_click_time};

#[cfg(windows)]
pub use input::clipboard_bytes;

#[cfg(windows)]
pub use input::{confirm_clipboard, set_clipboard_owner};

#[cfg(windows)]
pub mod cli;

#[cfg(windows)]
mod config_ui;

#[cfg(windows)]
pub mod settings_ui;
