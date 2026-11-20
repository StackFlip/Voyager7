//! The session mutex must cover every access to a mapped queue.
//! A writer publishes only after copying its record; abandoned writes leave head intact.

/// Version of the shared-memory layout; mismatches must fall back to scraping.
pub const VERSION: u32 = 18;
/// One MiB of queued data bounds latency and per-session committed memory.
pub const SLOT_COUNT: usize = 256;
/// UTF-8 payload limit. Chunk flags preserve API-call boundaries.
pub const PAYLOAD_BYTES: usize = 4096;

/// Meaning of one committed notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    /// UTF-8 terminal data, already converted from the output code page.
    Vt = 1,
    /// Number of accepted U+000A characters in a legacy write.
    LineFeeds = 2,
    /// Reconcile the console grid; LF alone is not a scroll count.
    Dirty = 3,
    /// Absolute current directory, UTF-16LE without a NUL, split on scalar-safe boundaries.
    CurrentDirectory = 4,
    /// Ordered cursor barrier; never an ordinary grid-dirty notification.
    CursorQuery = 5,
    /// Native `ReadConsole` echo starts after an ordered cursor synchronization.
    EchoBegin = 6,
    /// Acquire the final native echo before accepting subsequent VT.
    EchoEnd = 7,
    NativeGrid = 8,
    NativeCursor = 9,
    NativeCursorStyle = 10,
    NativeAttributes = 11,
    NativePalette = 12,
    OutputMode = 13,
    NativeScroll = 14,
    LegacyAcquire = 15,
    /// Native cells copied from outside the terminal viewport, in row order.
    NativeCells = 16,
    /// Transfer the active native buffer to the VT stream before the first escape.
    ImplicitVt = 17,
}

/// Payload-free activity header. No 4096-byte scratch or stack copy is needed to publish it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    pub buffer: u64,
    pub process: u32,
    pub kind: Kind,
    pub line_feeds: u32,
}

/// Owned record returned by the listener, with no reference into shared memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Record {
    pub sequence: u64,
    pub buffer: u64,
    pub process: u32,
    pub kind: u32,
    pub line_feeds: u32,
    pub length: u32,
    /// Bit 0: first chunk; bit 1: last chunk of this API call.
    /// For `CurrentDirectory` only, bit 2 on the first chunk claims console-reader ownership,
    /// and bit 3 beside it says the claiming process is an interactive shell.
    pub boundaries: u32,
    /// Must be zero; also makes all bytes of the mapped record explicit.
    pub reserved: u32,
    pub data: [u8; PAYLOAD_BYTES],
}

impl Record {
    fn valid_boundaries(&self) -> bool {
        self.boundaries <= 3
            || (self.kind == Kind::CurrentDirectory as u32
                && matches!(self.boundaries, 5 | 7 | 13 | 15))
    }
    /// Round trips and exhausted credit must wake a coalescing listener immediately.
    #[must_use]
    pub const fn requires_reply(&self) -> bool {
        matches!(self.kind, 5 | 6 | 7 | 13 | 15 | 17)
    }
    /// A round trip whose sender holds the session call lock until the listener
    /// answers it: cursor query, echo begin/end, output mode, implicit VT. A credit
    /// request (`LegacyAcquire`) is not one: its sender released the lock first.
    #[must_use]
    pub const fn holds_call_lock(&self) -> bool {
        matches!(self.kind, 5 | 6 | 7 | 13 | 17)
    }
    #[must_use]
    pub const fn empty(kind: Kind) -> Self {
        Self {
            sequence: 0,
            buffer: 0,
            process: 0,
            kind: kind as u32,
            line_feeds: 0,
            length: 0,
            boundaries: 3,
            reserved: 0,
            data: [0; PAYLOAD_BYTES],
        }
    }
}

/// Recoverable protocol failures; the adapter decides whether to wait or detach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Full,
    ListenerGone,
    Corrupt,
    Oversized,
    Exhausted,
}

/// Layout has no pointers or process-local handles. External mutex serialization is required.
#[derive(Debug)]
#[repr(C)]
pub struct Queue<const N: usize> {
    version: u32,
    listener_alive: u32,
    head: u64,
    tail: u64,
    records: [Record; N],
}

impl<const N: usize> Default for Queue<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Queue<N> {
    /// Initialize before exposing the mapping to producers.
    #[must_use]
    /// # Panics
    /// Panics if the queue has zero slots.
    pub const fn new() -> Self {
        assert!(N > 0);
        Self {
            version: VERSION,
            listener_alive: 1,
            head: 0,
            tail: 0,
            records: [Record::empty(Kind::Dirty); N],
        }
    }

    /// Initialize the header of a new zero-filled, privately owned mapping.
    pub fn initialize(&mut self) {
        self.version = VERSION;
        self.listener_alive = 1;
        self.head = 0;
        self.tail = 0;
    }

    /// Validate before reading records, including after abandoned mutex acquisition.
    /// # Errors
    /// Returns `Corrupt` for incompatible or damaged shared memory.
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION || self.tail > self.head || self.head - self.tail > N as u64 {
            return Err(Error::Corrupt);
        }
        Ok(())
    }

    /// Validated occupancy for diagnostics and fault-test synchronization.
    /// # Errors
    /// Returns `Corrupt` for invalid committed header state.
    pub fn len(&self) -> Result<u64, Error> {
        self.validate()?;
        Ok(self.head - self.tail)
    }

    /// Queue occupancy is read only while holding the session ownership lock.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.head == self.tail
    }
    /// Only the full-to-not-full transition needs a capacity wake.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        match self.head.checked_sub(self.tail) {
            Some(used) => used == N as u64,
            None => false,
        }
    }

    /// Fault-test-only immutable-header corruption, before opening any other endpoint.
    #[cfg(feature = "fault-tests")]
    pub fn invalidate_version_for_test(&mut self) {
        self.version = u32::MAX;
    }

    /// Stage a deliberately invalid unpublished slot for the disposable guest fault fixture.
    /// # Errors
    /// Returns normal queue validation/capacity failures.
    #[cfg(feature = "fault-tests")]
    pub fn stage_for_test(&mut self) -> Result<(), Error> {
        self.validate()?;
        if self.head - self.tail == N as u64 {
            return Err(Error::Full);
        }
        let index = usize::try_from(self.head % N as u64).map_err(|_| Error::Corrupt)?;
        let record = self.records.get_mut(index).ok_or(Error::Corrupt)?;
        record.kind = u32::MAX;
        record.length = u32::MAX;
        record.sequence = u64::MAX;
        Ok(())
    }

    /// Commit one record. No reservation is visible before its contents are complete.
    /// # Errors
    /// Returns capacity, lifetime, size, corruption, or sequence exhaustion errors.
    pub fn push(&mut self, mut record: Record) -> Result<u64, Error> {
        let slot = self.available_slot()?;
        if record.length as usize > PAYLOAD_BYTES {
            return Err(Error::Oversized);
        }
        if !(1..=17).contains(&record.kind) || !record.valid_boundaries() || record.reserved != 0 {
            return Err(Error::Corrupt);
        }
        validate_directory(&record)?;
        record.sequence = self.head + 1;
        copy_record(&record, self.records.get_mut(slot).ok_or(Error::Corrupt)?)?;
        Ok(self.commit())
    }

    /// Publish a legacy clock without constructing or copying unused payload bytes.
    /// # Errors
    /// Returns normal queue failures, or `Corrupt` for a payload-bearing kind.
    pub fn push_notice(&mut self, notice: Notice) -> Result<u64, Error> {
        if !matches!(notice.kind, Kind::LineFeeds | Kind::Dirty) {
            return Err(Error::Corrupt);
        }
        let slot = self.available_slot()?;
        let sequence = self.head + 1;
        let record = self.records.get_mut(slot).ok_or(Error::Corrupt)?;
        record.sequence = sequence;
        record.buffer = notice.buffer;
        record.process = notice.process;
        record.kind = notice.kind as u32;
        record.line_feeds = notice.line_feeds;
        record.length = 0;
        record.boundaries = 3;
        record.reserved = 0;
        Ok(self.commit())
    }

    /// Merge adjacent legacy activity from one producer without crossing any VT,
    /// cwd, dirty or query barrier. The committed tail retains the exact LF sum;
    /// the listener can consume the final notice even if no subsequent write occurs.
    /// # Errors
    /// Returns the same bounded queue failures as `push_notice`.
    pub fn push_coalesced_notice(&mut self, notice: Notice) -> Result<u64, Error> {
        self.validate()?;
        if self.listener_alive == 0 {
            return Err(Error::ListenerGone);
        }
        if self.head == u64::MAX {
            return Err(Error::Exhausted);
        }
        if notice.kind == Kind::LineFeeds && self.head != self.tail {
            let slot = usize::try_from((self.head - 1) % N as u64).map_err(|_| Error::Corrupt)?;
            let last = self.records.get_mut(slot).ok_or(Error::Corrupt)?;
            if last.kind == Kind::LineFeeds as u32
                && last.buffer == notice.buffer
                && last.process == notice.process
                && last.length == 0
                && last.boundaries == 3
                && let Some(sum) = last.line_feeds.checked_add(notice.line_feeds)
            {
                last.line_feeds = sum;
                return Ok(last.sequence);
            }
        }
        self.push_notice(notice)
    }

    fn available_slot(&self) -> Result<usize, Error> {
        self.validate()?;
        if self.listener_alive == 0 {
            return Err(Error::ListenerGone);
        }
        if self.head == u64::MAX {
            return Err(Error::Exhausted);
        }
        if self.head - self.tail == N as u64 {
            return Err(Error::Full);
        }
        usize::try_from(self.head % N as u64).map_err(|_| Error::Corrupt)
    }
    fn commit(&mut self) -> u64 {
        // Publish only a complete header/payload under the adapter's ownership lock.
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        self.head += 1;
        self.head
    }

    /// Consume one record, retaining exact session ordering.
    /// # Errors
    /// Returns `Corrupt` if the layout or committed sequence is invalid.
    pub fn pop(&mut self) -> Result<Option<Record>, Error> {
        self.validate()?;
        if self.tail == self.head {
            return Ok(None);
        }
        let slot = usize::try_from(self.tail % N as u64).map_err(|_| Error::Corrupt)?;
        let stored = self.records.get(slot).ok_or(Error::Corrupt)?;
        let mut record = Record::empty(Kind::Dirty);
        copy_record(stored, &mut record)?;
        if record.sequence != self.tail + 1 {
            return Err(Error::Corrupt);
        }
        if record.length as usize > PAYLOAD_BYTES
            || !(1..=17).contains(&record.kind)
            || !record.valid_boundaries()
            || record.reserved != 0
        {
            return Err(Error::Corrupt);
        }
        validate_directory(&record)?;
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        self.tail += 1;
        Ok(Some(record))
    }

    /// Whether a committed, unconsumed record is a round trip that holds the call
    /// lock (`Record::holds_call_lock`). Its sender cannot touch the console until
    /// the listener answers, so the listener may act under that sender's lock, as it
    /// does for the barrier itself, instead of waiting for a lock it alone can free.
    /// # Errors
    /// Returns `Corrupt` for an invalid committed header.
    pub fn awaiting_reply(&self) -> Result<bool, Error> {
        self.validate()?;
        for sequence in self.tail..self.head {
            let slot = usize::try_from(sequence % N as u64).map_err(|_| Error::Corrupt)?;
            if self
                .records
                .get(slot)
                .ok_or(Error::Corrupt)?
                .holds_call_lock()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Called under the session mutex before closing the listener's resources.
    pub fn close(&mut self) {
        self.listener_alive = 0;
    }
}

fn validate_directory(record: &Record) -> Result<(), Error> {
    if record.kind == Kind::CurrentDirectory as u32
        && (record.length == 0
            || !record.length.is_multiple_of(2)
            || record.buffer != 0
            || record.line_feeds != 0)
    {
        return Err(Error::Corrupt);
    }
    Ok(())
}

/// Copy initialized header/payload bytes only. Unused slot payload is never exposed by pop.
fn copy_record(source: &Record, target: &mut Record) -> Result<(), Error> {
    let length = source.length as usize;
    if length > PAYLOAD_BYTES {
        return Err(Error::Corrupt);
    }
    target.sequence = source.sequence;
    target.buffer = source.buffer;
    target.process = source.process;
    target.kind = source.kind;
    target.line_feeds = source.line_feeds;
    target.length = source.length;
    target.boundaries = source.boundaries;
    target.reserved = source.reserved;
    target
        .data
        .get_mut(..length)
        .ok_or(Error::Corrupt)?
        .copy_from_slice(source.data.get(..length).ok_or(Error::Corrupt)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesced_legacy_notices_preserve_sum_and_final_notice() {
        let mut queue = Queue::<8>::new();
        let mut expected = 0_u64;
        let mut received = 0_u64;
        for index in 0..1000 {
            let count = index % 5;
            expected += u64::from(count);
            queue
                .push_coalesced_notice(Notice {
                    kind: Kind::LineFeeds,
                    buffer: 7,
                    process: 42,
                    line_feeds: count,
                })
                .unwrap();
            if index % 7 == 0 {
                while let Some(record) = queue.pop().unwrap() {
                    received += u64::from(record.line_feeds);
                }
            }
        }
        while let Some(record) = queue.pop().unwrap() {
            received += u64::from(record.line_feeds);
        }
        assert_eq!(received, expected);
        assert_eq!(queue.pop(), Ok(None));
    }
    #[test]
    fn legacy_coalescing_never_crosses_writer_or_query_barriers() {
        let mut queue = Queue::<8>::new();
        let notice = Notice {
            kind: Kind::LineFeeds,
            buffer: 7,
            process: 42,
            line_feeds: 3,
        };
        assert_eq!(queue.push_coalesced_notice(notice), Ok(1));
        assert_eq!(queue.push_coalesced_notice(notice), Ok(1));
        assert_eq!(
            queue.push_coalesced_notice(Notice {
                process: 43,
                ..notice
            }),
            Ok(2)
        );
        assert_eq!(queue.push(Record::empty(Kind::CursorQuery)), Ok(3));
        assert_eq!(queue.push_coalesced_notice(notice), Ok(4));
        assert_eq!(queue.pop().unwrap().unwrap().line_feeds, 6);
        assert_eq!(queue.pop().unwrap().unwrap().process, 43);
        assert_eq!(queue.pop().unwrap().unwrap().kind, Kind::CursorQuery as u32);
        assert_eq!(queue.pop().unwrap().unwrap().line_feeds, 3);
    }
    #[test]
    fn compact_notice_overwrites_header_without_exposing_prior_payload() {
        let mut queue = Queue::<1>::new();
        let mut data = Record::empty(Kind::Vt);
        data.data.fill(0xa5);
        data.length = 4096;
        assert_eq!(queue.push(data), Ok(1));
        assert!(queue.pop().is_ok());
        let notice = Notice {
            kind: Kind::LineFeeds,
            buffer: 7,
            process: 42,
            line_feeds: 3,
        };
        assert_eq!(queue.push_notice(notice), Ok(2));
        assert_eq!(queue.push_notice(notice), Err(Error::Full));
        let record = queue
            .pop()
            .unwrap_or(None)
            .unwrap_or(Record::empty(Kind::Dirty));
        assert_eq!(record.sequence, 2);
        assert_eq!(record.buffer, 7);
        assert_eq!(record.process, 42);
        assert_eq!(record.line_feeds, 3);
        assert_eq!(record.kind, Kind::LineFeeds as u32);
        assert_eq!(record.length, 0);
        assert_eq!(record.boundaries, 3);
        assert_eq!(record.reserved, 0);
        assert!(record.data.iter().all(|byte| *byte == 0));
        assert_eq!(
            queue.push_notice(Notice {
                kind: Kind::Vt,
                ..notice
            }),
            Err(Error::Corrupt)
        );
    }

    #[test]
    fn directory_records_require_utf16_bytes_and_zero_buffer() {
        let mut queue = Queue::<1>::new();
        let mut record = Record::empty(Kind::CurrentDirectory);
        record.length = 3;
        assert_eq!(queue.push(record), Err(Error::Corrupt));
        record.length = 6;
        record.buffer = 1;
        assert_eq!(queue.push(record), Err(Error::Corrupt));
        record.buffer = 0;
        record
            .data
            .get_mut(..6)
            .unwrap()
            .copy_from_slice(b"C\0:\0\\\0");
        record.boundaries = 6;
        assert_eq!(queue.push(record), Err(Error::Corrupt));
        record.boundaries = 7;
        assert_eq!(queue.push(record), Ok(1));
        let path = queue.pop().unwrap().unwrap();
        assert_eq!(path.boundaries, 7);
        // A shell's claim carries bit 3; that bit alone, without the claim, is corrupt.
        record.boundaries = 11;
        assert_eq!(queue.push(record), Err(Error::Corrupt));
        record.boundaries = 15;
        assert_eq!(queue.push(record), Ok(2));
        assert_eq!(queue.pop().unwrap().unwrap().boundaries, 15);
        assert_eq!(path.kind, Kind::CurrentDirectory as u32);
        assert_eq!(path.data.get(..6), Some(&b"C\0:\0\\\0"[..]));
    }
    #[test]
    fn bounded_queue_preserves_order_across_wraps() {
        let mut queue = Queue::<2>::new();
        for sequence in 1..=1000 {
            assert_eq!(queue.push(Record::empty(Kind::Dirty)), Ok(sequence));
            let record = queue.pop().unwrap().unwrap();
            assert_eq!(record.sequence, sequence);
        }
        assert_eq!(queue.pop(), Ok(None));
    }

    #[test]
    fn capacity_and_listener_death_do_not_accept_data() {
        let mut queue = Queue::<1>::new();
        assert_eq!(queue.push(Record::empty(Kind::Dirty)), Ok(1));
        assert_eq!(queue.push(Record::empty(Kind::Dirty)), Err(Error::Full));
        queue.close();
        assert_eq!(
            queue.push(Record::empty(Kind::Vt)),
            Err(Error::ListenerGone)
        );
        assert_eq!(queue.pop().unwrap().unwrap().sequence, 1);
    }

    #[test]
    fn abandoned_unpublished_slot_is_overwritten() {
        let mut queue = Queue::<1>::new();
        queue.records[0].sequence = 900;
        queue.records[0].length = 7;
        assert_eq!(queue.pop(), Ok(None));
        queue.push(Record::empty(Kind::LineFeeds)).unwrap();
        assert_eq!(queue.pop().unwrap().unwrap().length, 0);
    }

    #[test]
    fn invalid_record_does_not_consume_sequence() {
        let mut queue = Queue::<1>::new();
        let mut record = Record::empty(Kind::Vt);
        record.kind = 999;
        assert_eq!(queue.push(record), Err(Error::Corrupt));
        record.kind = Kind::Vt as u32;
        record.length = 4097;
        assert_eq!(queue.push(record), Err(Error::Oversized));
        assert_eq!(queue.push(Record::empty(Kind::Dirty)), Ok(1));
    }

    #[test]
    fn sequence_exhaustion_never_wraps() {
        let mut queue = Queue::<1>::new();
        queue.head = u64::MAX;
        queue.tail = u64::MAX;
        assert_eq!(
            queue.push(Record::empty(Kind::Dirty)),
            Err(Error::Exhausted)
        );
    }

    #[test]
    fn corrupt_committed_data_fails_closed() {
        let mut queue = Queue::<1>::new();
        queue.push(Record::empty(Kind::Vt)).unwrap();
        queue.records[0].sequence = 2;
        assert_eq!(queue.pop(), Err(Error::Corrupt));
        queue.tail = 2;
        assert_eq!(queue.validate(), Err(Error::Corrupt));
    }
}

#[cfg(test)]
mod wake_tests {
    use super::{Kind, Record};
    #[test]
    fn blocking_records_bypass_activity_coalescing() {
        for kind in [
            Kind::CursorQuery,
            Kind::EchoBegin,
            Kind::EchoEnd,
            Kind::OutputMode,
            Kind::LegacyAcquire,
            Kind::ImplicitVt,
        ] {
            assert!(Record::empty(kind).requires_reply());
        }
        for kind in [
            Kind::Vt,
            Kind::LineFeeds,
            Kind::Dirty,
            Kind::CurrentDirectory,
        ] {
            assert!(!Record::empty(kind).requires_reply());
        }
    }
}
