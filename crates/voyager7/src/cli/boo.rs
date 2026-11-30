//! Temporary owner-requested easter egg. Remove this module and its dispatch arm.
//! Frame art: Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors.
//! MIT license: data/LICENSE and licenses/Ghostty-MIT.txt. Player is Voyager7 code.
use alloc::{string::String, vec::Vec};
/// The frames of `data/boo.z`. It stores the art by row, not by frame: one
/// stream per row (split at NUL) holding that row's line in every frame
/// (split at newlines), where `\x03` repeats the frame before. Rows change
/// little between frames, so this packs far smaller than whole frames
/// (scripts/gen-ghostty-cli.py writes it).
fn frames() -> Result<Vec<String>, String> {
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
        include_bytes!("data/boo.z"),
        1024 * 1024,
    )
    .map_err(|_| String::from("invalid boo frames"))?;
    let rows = core::str::from_utf8(&bytes).map_err(|_| "invalid boo UTF-8")?;
    let count = rows
        .split('\0')
        .next()
        .map_or(0, |row| row.split('\n').count());
    // Bounded: the art is 235 frames.
    let mut frames = alloc::vec![String::new(); count.min(235)];
    for (row, lines) in rows.split('\0').enumerate() {
        let mut previous = "";
        for (frame, line) in frames.iter_mut().zip(lines.split('\n')) {
            if line != "\x03" {
                previous = line;
            }
            if row > 0 {
                frame.push('\n');
            }
            frame.push_str(previous);
        }
    }
    Ok(frames)
}
pub fn run() -> Result<(), String> {
    let frames = frames()?;
    let mut console = crate::platform::cli::Animation::new().map_err(|e| {
        if e == 50 {
            return String::from("boo: this console does not support VT animation. On Windows 7, Voyager7 requires the console hook (not connected yet).");
        }
        alloc::format!(
            "boo: requires a console at least 100 columns by 41 rows. Enlarge the terminal and retry with voyager7.com +boo (Windows error {e})"
        )
    })?;
    // Interactive playback owns this loop until Escape or Ctrl+C. Each iteration
    // processes exactly the bounded 235-frame sequence, without shared state.
    loop {
        for frame in &frames {
            if console.stopped() {
                return Ok(());
            }
            let start = crate::platform::fonts::ticks();
            console
                .frame(frame)
                .map_err(|e| alloc::format!("boo write: {e}"))?;
            if console.interactive() {
                let elapsed = crate::platform::fonts::elapsed_us(start);
                if elapsed < 33_333 {
                    crate::platform::pause_ms(
                        u32::try_from(33_333 - elapsed).unwrap_or(0).div_ceil(1000),
                    );
                }
            }
        }
        if !console.interactive() {
            return Ok(());
        }
    }
}
