//! Opt-in bounded protocol evidence. Timing runs leave this disabled.
use alloc::string::String;
use core::fmt::Write;
const BYTES: usize = 65536;
pub(super) struct Trace {
    path: String,
    bytes: String,
}
impl Trace {
    pub(super) fn new() -> Self {
        let path = v7_platform_windows::fonts::environment("V7_SCRAPER_HOOK_TRACE");
        let bytes = String::with_capacity(if path.is_empty() { 0 } else { BYTES });
        Self { path, bytes }
    }
    pub(super) fn record(&mut self, record: &v7_hook::protocol::Record) {
        if self.path.is_empty() || self.bytes.len() + 192 > BYTES {
            return;
        }
        let _ = write!(
            self.bytes,
            "{} kind={} pid={} buffer={} length={} data=",
            record.sequence, record.kind, record.process, record.buffer, record.length
        );
        for byte in record.data.iter().take((record.length as usize).min(32)) {
            let _ = write!(self.bytes, "{byte:02x}");
        }
        self.bytes.push('\n');
        assert!(self.bytes.len() <= BYTES);
    }
}
impl Trace {
    pub(super) fn released(&mut self, buffer: u64, active: Option<u64>) {
        if self.path.is_empty() || self.bytes.len() + 192 > BYTES {
            return;
        }
        let _ = writeln!(self.bytes, "released buffer={buffer} active={active:?}");
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        if !self.path.is_empty() {
            let _ = v7_platform_windows::write_file(&self.path, self.bytes.as_bytes());
        }
    }
}

/// Lightweight QPC boundaries. File I/O is deferred until graceful agent exit.
pub(super) struct Stages {
    path: String,
    rows: String,
    stamps: [i64; 6],
}
impl Stages {
    pub(super) fn new() -> Self {
        let path = v7_platform_windows::fonts::environment("V7_SCRAPER_STAGE_TRACE");
        Self {
            rows: String::with_capacity(if path.is_empty() { 0 } else { BYTES }),
            path,
            stamps: [0; 6],
        }
    }
    pub(super) fn mark(&mut self, index: usize) {
        if !self.path.is_empty()
            && let Some(stamp) = self.stamps.get_mut(index)
        {
            *stamp = v7_platform_windows::fonts::ticks();
        }
    }
    pub(super) fn emitted(&mut self) {
        if self.path.is_empty() || self.rows.len() + 192 > BYTES {
            return;
        }
        self.mark(5);
        let [input, wake, begin, observed, publication, complete] = self.stamps;
        let _ = writeln!(
            self.rows,
            "{input},{wake},{begin},{observed},{publication},{complete}"
        );
    }
}
impl Drop for Stages {
    fn drop(&mut self) {
        if !self.path.is_empty() {
            let _ = v7_platform_windows::write_file(&self.path, self.rows.as_bytes());
        }
    }
}
