//! Temporary owner-requested easter egg. Remove this module and its dispatch arm.
//! Frame art: Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors.
//! MIT license: data/LICENSE and licenses/Ghostty-MIT.txt. Player is Voyager7 code.
use super::output;
use alloc::string::String;
pub fn run() -> Result<(), String> {
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
        include_bytes!("data/boo.z"),
        1024 * 1024,
    )
    .map_err(|_| String::from("invalid boo frames"))?;
    let data = core::str::from_utf8(&bytes).map_err(|_| "invalid boo UTF-8")?;
    let console = crate::platform::cli::Animation::new().map_err(|e| {
        alloc::format!(
            "boo: requires a console at least 100 columns by 41 rows (Windows error {e})"
        )
    })?;
    // Interactive playback owns this loop until Escape or Ctrl+C. Each iteration
    // processes exactly the bounded 235-frame sequence, without shared state.
    loop {
        for frame in data.split('\0').take(235) {
            if console.stopped() {
                return Ok(());
            }
            console.home();
            output(frame)?;
            if console.interactive() {
                crate::platform::pause_ms(33);
            }
        }
        if !console.interactive() {
            return Ok(());
        }
    }
}
