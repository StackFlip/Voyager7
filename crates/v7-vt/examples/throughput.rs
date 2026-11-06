#![cfg_attr(windows, no_std)]
#![cfg_attr(not(windows), forbid(unsafe_code))]
#![cfg_attr(windows, no_main)]
extern crate alloc;
#[cfg(windows)]
use alloc::format;
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use v7_vt::Terminal;

const STREAM_BYTES: usize = 32 * 1024 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;
const STREAMS: [(&str, &str); 4] = [
    ("plain", "The quick brown fox jumps over the lazy dog.\r\n"),
    (
        "sgr",
        "\x1b[31mred\x1b[0m \x1b[38;2;12;200;40mgreen\x1b[0m\r\n",
    ),
    ("unicode", "漢字かなカナ中文 😀🚀👩‍💻 café\r\n"),
    ("cursor", "\x1b[Hhello\x1b[12;40Hworld\x1b[2D\x1b[1A!\x1b[K"),
];

fn stream(pattern: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(STREAM_BYTES + pattern.len());
    for _ in 0..STREAM_BYTES.div_ceil(pattern.len()) {
        bytes.extend_from_slice(pattern.as_bytes());
    }
    assert!(bytes.len() >= STREAM_BYTES);
    bytes
}

fn measure(bytes: &[u8]) -> Result<u64, v7_vt::Error> {
    let mut terminal = Terminal::new(120, 40)?;
    // Prime allocation and scrollback before the timed section.
    for chunk in bytes
        .get(..1024 * 1024)
        .ok_or(v7_vt::Error(-1))?
        .chunks(CHUNK_BYTES)
    {
        terminal.write(chunk);
    }
    let start = clock::now();
    for chunk in bytes.chunks(CHUNK_BYTES) {
        terminal.write(core::hint::black_box(chunk));
    }
    let elapsed = clock::now() - start;
    core::hint::black_box(&terminal);
    assert!(elapsed > 0);
    Ok(elapsed)
}

fn benchmark() -> Result<String, v7_vt::Error> {
    let mut report = String::new();
    for (name, pattern) in STREAMS {
        let bytes = stream(pattern);
        let mut samples = [0_u64; 3];
        for sample in &mut samples {
            *sample = measure(&bytes)?;
        }
        samples.sort_unstable();
        let median = samples.get(1).copied().unwrap_or(0);
        assert!(median > 0);
        let rate = u64::try_from(bytes.len()).unwrap_or(0) * 1_000_000_000 / median;
        writeln!(
            report,
            "{name}: bytes={} median_ns={median} MB/s={}.{:02} samples_ns={samples:?}",
            bytes.len(),
            rate / 1_000_000,
            rate % 1_000_000 / 10_000
        )
        .map_err(|_| v7_vt::Error(-1))?;
    }
    Ok(report)
}

#[cfg(not(windows))]
mod clock {
    use std::{sync::OnceLock, time::Instant};
    pub fn now() -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        u64::try_from(START.get_or_init(Instant::now).elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}
#[cfg(not(windows))]
fn main() -> Result<(), v7_vt::Error> {
    print!("{}", benchmark()?);
    Ok(())
}
#[cfg(windows)]
mod clock {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceCounter(value: *mut i64) -> i32;
        fn QueryPerformanceFrequency(value: *mut i64) -> i32;
    }
    pub fn now() -> u64 {
        let (mut ticks, mut frequency) = (0_i64, 0_i64);
        // SAFETY: Both pointers refer to writable i64 values for the duration of the calls.
        unsafe {
            assert_ne!(QueryPerformanceCounter(&raw mut ticks), 0);
            assert_ne!(QueryPerformanceFrequency(&raw mut frequency), 0);
        }
        assert!(frequency > 0);
        let nanoseconds = i128::from(ticks) * 1_000_000_000 / i128::from(frequency);
        u64::try_from(nanoseconds).unwrap_or(0)
    }
}
#[cfg(windows)]
v7_platform_windows::entry!(run);
#[cfg(windows)]
fn run() -> u32 {
    match benchmark() {
        Ok(report) => {
            v7_platform_windows::debug(&report);
            u32::from(
                v7_platform_windows::write_file(r"C:\v7\w10\throughput.txt", report.as_bytes())
                    .is_err(),
            )
        }
        Err(error) => {
            v7_platform_windows::debug(&format!("{error}\n"));
            1
        }
    }
}
