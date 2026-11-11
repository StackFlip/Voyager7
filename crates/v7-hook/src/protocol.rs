//! The session mutex must cover every access to a mapped queue.
//! A writer publishes only after copying its record; abandoned writes leave head intact.

/// Version of the shared-memory layout; mismatches must fall back to scraping.
pub const VERSION: u32 = 1;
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
    pub boundaries: u32,
    /// Must be zero; also makes all bytes of the mapped record explicit.
    pub reserved: u32,
    pub data: [u8; PAYLOAD_BYTES],
}

impl Record {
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

    /// Commit one record. No reservation is visible before its contents are complete.
    /// # Errors
    /// Returns capacity, lifetime, size, corruption, or sequence exhaustion errors.
    pub fn push(&mut self, mut record: Record) -> Result<u64, Error> {
        self.validate()?;
        if self.listener_alive == 0 {
            return Err(Error::ListenerGone);
        }
        if record.length as usize > PAYLOAD_BYTES {
            return Err(Error::Oversized);
        }
        if self.head == u64::MAX {
            return Err(Error::Exhausted);
        }
        if self.head - self.tail == N as u64 {
            return Err(Error::Full);
        }
        if !(1..=3).contains(&record.kind) || record.boundaries > 3 || record.reserved != 0 {
            return Err(Error::Corrupt);
        }
        record.sequence = self.head + 1;
        let slot = usize::try_from(self.head % N as u64).map_err(|_| Error::Corrupt)?;
        *self.records.get_mut(slot).ok_or(Error::Corrupt)? = record;
        // The Windows adapter places a release fence before releasing the mutex.
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        self.head += 1;
        Ok(record.sequence)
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
        let record = *self.records.get(slot).ok_or(Error::Corrupt)?;
        if record.sequence != self.tail + 1 {
            return Err(Error::Corrupt);
        }
        if record.length as usize > PAYLOAD_BYTES
            || !(1..=3).contains(&record.kind)
            || record.boundaries > 3
            || record.reserved != 0
        {
            return Err(Error::Corrupt);
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        self.tail += 1;
        Ok(Some(record))
    }

    /// Called under the session mutex before closing the listener's resources.
    pub fn close(&mut self) {
        self.listener_alive = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
