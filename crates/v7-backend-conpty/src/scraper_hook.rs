//! Hook endpoint owned by the console agent. Ring data is drained before reconciliation.
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use v7_hook::{
    initialization::Initialization,
    injector::{self, Loaded},
    legacy::{Answer, answer},
    transport::{Endpoint, Error},
};
use windows_sys::Win32::{Foundation::HANDLE, System::Threading::GetCurrentProcessId};

#[derive(Clone, Copy)]
pub(super) struct Barrier {
    pub(super) kind: u32,
    pub(super) process: u32,
    pub(super) buffer: u64,
    pub(super) sequence: u64,
    pub(super) value: u64,
    /// A native output mode lent to this unhooked child for its lifetime, or 0.
    pub(super) child: u32,
    /// The barrier lends a VT-owned buffer to native output (to `child`, or to
    /// native cells when `child` is 0), keeping the owner's requested mode.
    pub(super) lend: bool,
}
#[allow(clippy::struct_excessive_bools)] // Independent facts about the last drain.
pub(super) struct Hook {
    endpoint: Endpoint,
    /// The agent's console and the buffer identity bound to the shell's output.
    console: HANDLE,
    buffer: u64,
    trace: crate::scraper_trace::Trace,
    cwd: v7_backend_scraper::cwd::Cwd,
    pub(super) ownership: v7_backend_scraper::ownership::Ownership,
    owners: Vec<(u32, u64, crate::windows::Handle)>,
    vt: Vec<u8>,
    control: String,
    grid: crate::scraper_grid::Grid,
    defaults: u16,
    cursor_size: Option<u32>,
    modes: [u32; 256],
    implicit_buffer: Option<u64>,
    pub(super) barrier: Option<Barrier>,
    pub(super) handoff: bool,
    pub(super) line_feeds: u64,
    text: Vec<u8>,
    /// Replayed text as VT, forwarded only after the call lock is released.
    replayed: Vec<u8>,
    /// Published text arrived with no open stream; the viewport must be repainted from native cells.
    resync: bool,
    /// The last drain left the record queue empty.
    empty: bool,
    /// This hook owns the call lock; replayed text waits for its release.
    holding: bool,
    /// The grid the agent's model took for DECCOLM or RIS; the hidden console follows.
    pub(super) columns: Option<(u16, u16)>,
    /// A VT-owned buffer lent to native output: while an unhooked child lives,
    /// or (no child) since a program drew native cells on it.
    lent: Option<(u64, Option<crate::windows::Handle>)>,
    /// The lend ends: capture the final native screen before any later record.
    pub(super) reclaim: bool,
    /// The VT text that ends a cell lend, applied once the native screen is captured.
    deferred: Option<v7_hook::protocol::Record>,
    /// The agent shows a screen buffer some program activated, not its primary.
    pub(super) alternate: bool,
}
impl Barrier {
    fn new(record: &v7_hook::protocol::Record, payload: &[u8]) -> Result<Self, u32> {
        let word = |range: core::ops::Range<usize>| payload.get(range).ok_or(87_u32);
        Ok(Self {
            kind: record.kind,
            process: record.process,
            buffer: record.buffer,
            sequence: record.sequence,
            value: if record.kind == 13 {
                u64::from_le_bytes(word(0..8)?.try_into().map_err(|_| 87_u32)?)
            } else {
                0
            },
            child: if record.kind == 13 && payload.len() == 12 {
                u32::from_le_bytes(word(8..12)?.try_into().map_err(|_| 87_u32)?)
            } else {
                0
            },
            lend: record.kind == 13 && payload.len() == 12,
        })
    }
}
/// Proof that the call lock is held and everything published under it was handed over.
pub(super) struct Held {
    token: u64,
    buffer: u64,
}
impl Hook {
    pub(super) fn inject(
        process: HANDLE,
        thread: HANDLE,
        pid: u32,
        console: HANDLE,
        defaults: (u16, Option<u32>),
        output: v7_hook::modes::Output,
    ) -> Option<Self> {
        let result = Self::start(process, thread, pid, console, defaults, output);
        let diagnostic = v7_platform_windows::fonts::environment("V7_SCRAPER_DIAGNOSTIC");
        if !diagnostic.is_empty() {
            let status = match &result {
                Ok(_) => "acknowledged",
                Err(error) => error.as_str(),
            };
            let _ = v7_platform_windows::write_file(
                &format!("{diagnostic}.hook"),
                format!("pid={pid} {status}\r\n").as_bytes(),
            );
        }
        match result {
            Ok(hook) => Some(hook),
            Err(error) => {
                let message: Vec<u16> = format!("Voyager7: scraper-only session: {error}\n")
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                // SAFETY: Terminated diagnostic string remains live during the call.
                unsafe {
                    windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringW(
                        message.as_ptr(),
                    );
                }
                None
            }
        }
    }
    fn start(
        process: HANDLE,
        thread: HANDLE,
        pid: u32,
        console: HANDLE,
        defaults: (u16, Option<u32>),
        output: v7_hook::modes::Output,
    ) -> Result<Self, String> {
        let (endpoint, names) = Endpoint::listen().map_err(|e| format!("endpoint {e:?}"))?;
        endpoint.enable_legacy_activity();
        endpoint.enable_integration();
        endpoint.enable_legacy_credit();
        endpoint.apply_output(output);
        let identity = endpoint
            .allocate_buffer()
            .ok_or_else(|| String::from("buffer registry full"))?;
        if !endpoint.set_active_buffer(identity) {
            return Err(String::from("active buffer rejected"));
        }
        // SAFETY: Process id identifies this live agent, which owns the listener.
        let mut config = Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
        config.bind_standard_output(identity);
        let (_, exe) =
            crate::scraper::executable_path().map_err(|e| format!("executable path {e}"))?;
        let image = crate::hook_cache::image(&exe).map_err(|e| format!("hook image {e}"))?;
        // SAFETY: The agent owns this suspended shell and its stdout/stderr console bindings.
        let loaded =
            unsafe { injector::apc::initialize(process, thread, pid, &image.path, &config) }
                .map_err(|e| format!("injection {e:?}"))?;
        if loaded != Loaded::Acknowledged {
            return Err(format!("injection {loaded:?}"));
        }
        Ok(Self {
            endpoint,
            console,
            buffer: identity,
            trace: crate::scraper_trace::Trace::new(),
            cwd: v7_backend_scraper::cwd::Cwd::new(pid),
            ownership: v7_backend_scraper::ownership::Ownership::default(),
            owners: Vec::with_capacity(256),
            vt: Vec::with_capacity(65536),
            control: String::with_capacity(256),
            grid: crate::scraper_grid::Grid::new(defaults.0)
                .map_err(|code| format!("grid {code}"))?,
            defaults: defaults.0,
            cursor_size: defaults.1,
            modes: [3; 256],
            implicit_buffer: None,
            barrier: None,
            handoff: false,
            line_feeds: 0,
            text: alloc::vec![0; crate::scraper_acquire::TEXT_CHUNK],
            replayed: Vec::with_capacity(4 * crate::scraper_acquire::TEXT_CHUNK),
            resync: false,
            empty: true,
            holding: false,
            columns: None,
            lent: None,
            reclaim: false,
            deferred: None,
            alternate: false,
        })
    }
    pub(super) fn credit(&self) -> bool {
        self.endpoint.legacy_credit()
    }
    pub(super) fn pending_acquisition(&self) -> bool {
        self.endpoint.legacy_pending()
    }
    /// Take the call lock without waiting and hand over everything producers
    /// published under it, so the native capture that follows is never older than
    /// replayed text. None: a producer owns the lock, or a barrier comes first.
    pub(super) fn hold_drained(
        &mut self,
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
        frames: &mut crate::scraper_acquire::Frames,
    ) -> Result<Option<Held>, u32> {
        // An activated alternate buffer is scraped without a ledger.
        let Some(buffer) = self.shown() else {
            return Ok(None);
        };
        // SAFETY: Every path below releases this token or passes it on in Held.
        let Some(token) = (unsafe { self.endpoint.try_hold_call() }).map_err(|_| 109_u32)? else {
            self.endpoint.profile_add(v7_hook::perf::ACQUIRE_BUSY, 1);
            // Ordinary polling must not force a synchronous producer stop on lock contention.
            // Exhausted credit already blocks producers until this acquisition succeeds.
            return Ok(None);
        };
        let mut drained = Ok(false);
        self.holding = true;
        for _ in 0..64 {
            drained = self.drain(output, terminal, frames, true).map(|_| {
                self.barrier.is_none()
                    && !self.reclaim
                    && !self.handoff
                    && self.empty
                    && !self.endpoint.text_pending()
            });
            if drained != Ok(false) || self.barrier.is_some() || self.reclaim || self.handoff {
                break;
            }
        }
        if drained == Ok(true) {
            return Ok(Some(Held { token, buffer }));
        }
        self.holding = false;
        // SAFETY: This is the unique unreleased token acquired above.
        unsafe { self.endpoint.release_held_call(token) }.map_err(|_| 109_u32)?;
        self.forward(output)?;
        drained.map(|_| None)
    }
    /// Answer producers waiting on a buffer this agent never reads (`legacy::answer`):
    /// release its ledger unread. Left pending, every producer's console call times out.
    pub(super) fn release_unshown(&mut self) -> Result<(), u32> {
        let shown = self.shown();
        let unshown = |endpoint: &Endpoint| {
            endpoint
                .legacy_pending_buffer()
                .filter(|&buffer| answer(buffer, shown) == Answer::Release)
        };
        if unshown(&self.endpoint).is_none() {
            return Ok(());
        }
        // SAFETY: Every path below releases this token.
        let Some(token) = (unsafe { self.endpoint.try_hold_call() }).map_err(|_| 109_u32)? else {
            return Ok(());
        };
        // The request may have been answered, or its buffer shown, before the lock was taken.
        let result = match unshown(&self.endpoint) {
            Some(buffer) => {
                self.trace.released(buffer, shown);
                // SAFETY: The token above holds the call lock for this ledger access.
                unsafe {
                    self.endpoint.held_legacy(buffer, |ledger| {
                        ledger.release();
                        Ok(())
                    })
                }
                .and_then(|()| self.endpoint.complete_legacy(buffer, 0))
                .map_err(|error| match error {
                    Error::OperatingSystem(code) => code,
                    _ => 109,
                })
            }
            None => Ok(()),
        };
        // SAFETY: This is the unique unreleased token acquired above.
        let released = unsafe { self.endpoint.release_held_call(token) }.map_err(|_| 109_u32);
        result.and(released)
    }
    /// Capture under the held lock, publish the outcome to waiting producers, release.
    #[allow(clippy::needless_pass_by_value)] // Consuming the proof rules out a second release.
    pub(super) fn capture(
        &mut self,
        held: Held,
        action: impl FnOnce(&mut v7_hook::legacy::Ledger) -> Result<bool, u32>,
    ) -> Result<Option<bool>, u32> {
        let code = |error| match error {
            Error::OperatingSystem(code) => code,
            Error::Timeout => 1460,
            _ => 109,
        };
        let vt = self.ownership.vt();
        let started = v7_hook::perf::ticks();
        // SAFETY: Held proves this hook owns the call token until the release below.
        let outcome = unsafe {
            self.endpoint.held_legacy(held.buffer, |ledger| {
                Ok(if vt {
                    ledger.invalidate();
                    Ok(false)
                } else {
                    action(ledger)
                })
            })
        };
        if !vt {
            self.endpoint.profile_add(
                v7_hook::perf::ACQUIRE_TICKS,
                v7_hook::perf::ticks().saturating_sub(started),
            );
            self.endpoint.profile_add(v7_hook::perf::ACQUISITIONS, 1);
        }
        let result = match outcome {
            Ok(Ok(changed)) => self
                .endpoint
                .complete_legacy(held.buffer, 0)
                .map(|()| Some(changed))
                .map_err(code),
            // The console moved during the read: keep producers stopped and read again.
            Ok(Err(1237)) => self
                .endpoint
                .request_legacy(held.buffer)
                .map(|()| None)
                .map_err(code),
            Ok(Err(error)) => {
                let _ = self.endpoint.complete_legacy(held.buffer, error);
                Err(error)
            }
            Err(error) => Err(code(error)),
        };
        // SAFETY: Held carried the unique unreleased token from hold_drained.
        let released = unsafe { self.endpoint.release_held_call(held.token) }.map_err(|_| 109_u32);
        self.holding = false;
        result.and_then(|value| released.map(|()| value))
    }
    /// True once after published text had to be dropped.
    pub(super) fn take_resync(&mut self) -> bool {
        core::mem::take(&mut self.resync)
    }
    pub(super) fn pause(&self, paused: bool) -> Result<(), u32> {
        self.endpoint.pause_producers(paused).map_err(|_| 109_u32)
    }
    /// Caller releases the token before dropping this hook, including every error path.
    pub(super) unsafe fn hold(&mut self) -> Result<Option<u64>, u32> {
        // SAFETY: The caller retains the hook and pairs this token with release.
        unsafe { self.endpoint.try_hold_call().map_err(|_| 109_u32) }
    }
    pub(super) unsafe fn release(&self, token: u64) -> Result<(), u32> {
        // SAFETY: The caller provides this hook's sole unreleased token.
        unsafe { self.endpoint.release_held_call(token).map_err(|_| 109_u32) }
    }
    /// A producer owns the call lock and waits for this agent to answer a round
    /// trip (cursor query, mode or echo barrier) queued behind the records the
    /// agent holds back. It touches neither the console nor the ledger until that
    /// answer, so the agent may act under its lock, as it does for barriers.
    pub(super) fn producer_waiting(&mut self) -> Result<bool, u32> {
        self.endpoint.awaiting_reply().map_err(|_| 109_u32)
    }
    /// # Safety
    /// The call lock stays held for the whole capture: by this hook's `hold()`
    /// token, or by a producer that `producer_waiting` showed blocked on a reply.
    pub(super) unsafe fn capture_held(
        &mut self,
        action: impl FnOnce(&mut v7_hook::legacy::Ledger) -> Result<bool, u32>,
    ) -> Result<bool, u32> {
        let Some(buffer) = self.shown() else {
            return Ok(false);
        };
        // SAFETY: The caller owns hold()'s token throughout this callback and keeps this hook live.
        let result = unsafe {
            self.endpoint.held_legacy(buffer, |ledger| {
                action(ledger).map_err(Error::OperatingSystem)
            })
        };
        let result = result.map_err(|error| match error {
            Error::OperatingSystem(code) => code,
            _ => 109_u32,
        });
        if result == Err(crate::scraper_settle::MOVED) {
            // The console moved during the read: keep producers stopped until a
            // later acquisition reads it. A failed completion would fail their calls.
            self.endpoint.request_legacy(buffer).map_err(|_| 109_u32)?;
            return result;
        }
        self.endpoint
            .complete_legacy(buffer, result.as_ref().err().copied().unwrap_or(0))
            .map_err(|_| 109_u32)?;
        result
    }
    pub(super) fn arm_notifications(&mut self, armed: bool) -> Result<(), u32> {
        self.endpoint.arm_notifications(armed).map_err(|_| 109_u32)
    }
    pub(super) fn event(&self) -> HANDLE {
        self.endpoint.data_event()
    }
    fn flush_vt(&mut self, output: HANDLE, terminal: &mut v7_vt::Terminal) -> Result<(), u32> {
        if !self.vt.is_empty() {
            terminal.write(&self.vt);
            crate::scraper::send(output, 0, &self.vt)?;
            self.vt.clear();
            if let Some(request) = terminal.take_column_resize_request() {
                self.columns = Some((request.columns, request.rows));
            }
        }
        Ok(())
    }
    /// Replay published console text onto the viewport frame, keeping its VT form
    /// until `forward`: a full pipe must never stall a producer behind the call lock.
    fn replay(&mut self, frames: &mut crate::scraper_acquire::Frames) -> Result<(), u32> {
        for _ in 0..=v7_hook::transport::TEXT_BYTES / crate::scraper_acquire::TEXT_CHUNK {
            let count = self.endpoint.take_text(&mut self.text);
            if count == 0 {
                break;
            }
            match frames.replay(self.text.get(..count).ok_or(87_u32)?) {
                Some(vt) => self.replayed.extend_from_slice(vt.as_bytes()),
                None => self.resync = true,
            }
        }
        Ok(())
    }
    /// Send replayed text to the UI. Call with the call lock released, before any later frame.
    pub(super) fn forward(&mut self, output: HANDLE) -> Result<(), u32> {
        if !self.replayed.is_empty() {
            crate::scraper::send(output, 0, &self.replayed)?;
            self.replayed.clear();
        }
        Ok(())
    }
    /// Consume queued records. Text is replayed when `flush` is set, and always
    /// before a record whose effect is ordered after earlier console output.
    pub(super) fn drain(
        &mut self,
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
        frames: &mut crate::scraper_acquire::Frames,
        flush: bool,
    ) -> Result<bool, u32> {
        if self.barrier.is_some() || self.reclaim {
            return Ok(true);
        }
        let (mut dirty, line_feeds) = self.endpoint.take_legacy_activity();
        self.line_feeds = self.line_feeds.saturating_add(line_feeds);
        let mut empty = false;
        let mut replayed = false;
        for _ in 0..256 {
            // Records after the lent child's exit follow its last native output.
            if self.lent_exited() {
                self.reclaim = true;
                break;
            }
            let record = if let Some(record) = self.deferred.take() {
                record
            } else {
                match self.endpoint.receive(0) {
                    Ok(Some(record)) => record,
                    Ok(None) | Err(Error::Timeout) => {
                        empty = true;
                        break;
                    }
                    Err(_) => return Err(109),
                }
            };
            // VT text ends a cell lend; the cells drawn so far are read first.
            if record.kind == 1 && self.cell_lent(record.buffer) {
                self.deferred = Some(record);
                self.reclaim = true;
                break;
            }
            if !replayed && !matches!(record.kind, 2..=4 | 15) {
                self.replay(frames)?;
                if !self.holding {
                    self.forward(output)?;
                }
                replayed = true;
            }
            let switching = self.columns.is_none();
            dirty |= self.consume(&record, output, terminal)?;
            // Stop at the record that switched columns, so the hidden console
            // follows before any later record is applied.
            if self.barrier.is_some() || (switching && self.columns.is_some()) {
                break;
            }
        }
        if flush && !replayed {
            self.replay(frames)?;
        }
        if !self.holding {
            self.forward(output)?;
        }
        dirty |= self.endpoint.text_pending();
        self.empty = empty;
        self.flush_vt(output, terminal)?;
        self.owners.retain(|(_, buffer, process)| {
            // SAFETY: Each synchronization handle is owned until removed from this vector.
            (unsafe {
                windows_sys::Win32::System::Threading::WaitForSingleObject(process.0, 0)
                    != windows_sys::Win32::Foundation::WAIT_OBJECT_0
            }) && buffer
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| self.modes.get(index))
                .is_some_and(|mode| mode & 4 != 0)
        });
        let implicit_owner = self
            .implicit_buffer
            .is_some_and(|buffer| self.endpoint.active_buffer() == Some(buffer));
        self.handoff |= self
            .ownership
            .reconcile(empty, implicit_owner || !self.owners.is_empty());
        Ok(dirty || self.handoff)
    }
    /// Foreground console-reader claims seen so far and whether the latest is a shell.
    pub(super) fn foreground(&self) -> (u64, bool) {
        self.cwd.foreground()
    }
    fn consume(
        &mut self,
        record: &v7_hook::protocol::Record,
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<bool, u32> {
        self.trace.record(record);
        let mut dirty = false;
        let payload = record.data.get(..record.length as usize).ok_or(87_u32)?;
        // Native controls on a lent buffer act on cells the scraper reads anyway;
        // replaying them as VT would take the buffer back from those cells.
        if matches!(record.kind, 8..=11 | 14 | 16) && self.lent_buffer(record.buffer) {
            return Ok(true);
        }
        if record.kind != 1 || self.vt.len() + payload.len() > 65536 {
            self.flush_vt(output, terminal)?;
        }
        if let Some(osc) = self.cwd.observe(
            record.sequence,
            record.process,
            record.kind,
            record.boundaries,
            payload,
        ) {
            crate::scraper::send(output, 0, osc)?;
        }
        match record.kind {
            1 => {
                dirty = true;
                let index = usize::try_from(record.buffer.checked_sub(1).ok_or(87_u32)?)
                    .map_err(|_| 87_u32)?;
                *self.modes.get_mut(index).ok_or(87_u32)? |= 4;
                self.ownership.streamed();
                self.track(record.process, record.buffer)?;
                self.vt.extend_from_slice(payload);
            }
            2 => {
                self.line_feeds = self.line_feeds.saturating_add(u64::from(record.line_feeds));
                dirty = true;
            }
            3 | 15 => dirty = true,
            6 | 7 | 13 | 17 => self.barrier = Some(Barrier::new(record, payload)?),
            16 => {
                self.grid.native_cells(terminal, payload, |bytes| {
                    crate::scraper::send(output, 0, bytes)
                })?;
                dirty = true;
            }
            8 | 14 => {
                if record.kind == 8 {
                    self.fill(payload, output, terminal)?;
                } else {
                    self.scroll(payload, output, terminal)?;
                }
                dirty = true;
            }
            9..=11 => {
                self.native_control(record.kind, payload, output, terminal)?;
                self.ownership.streamed();
                self.track(record.process, record.buffer)?;
                dirty = true;
            }
            5 => self.answer_cursor(record, terminal)?,
            _ => {}
        }
        Ok(dirty)
    }
    fn fill(
        &mut self,
        payload: &[u8],
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<(), u32> {
        let word = |offset| -> Result<u16, u32> {
            Ok(u16::from_le_bytes(
                payload
                    .get(offset..offset + 2)
                    .ok_or(87_u32)?
                    .try_into()
                    .map_err(|_| 87_u32)?,
            ))
        };
        let fill = crate::scraper_grid::Fill {
            column: word(0)?,
            row: word(2)?,
            count: u32::from_le_bytes(
                payload
                    .get(4..8)
                    .ok_or(87_u32)?
                    .try_into()
                    .map_err(|_| 87_u32)?,
            ),
            value: word(8)?,
            width: word(10)?,
            top: word(12)?,
            attributes: word(14)? != 0,
        };
        self.grid.fill(terminal, fill, |bytes| {
            crate::scraper::send(output, 0, bytes)
        })?;
        Ok(())
    }
    fn scroll(
        &mut self,
        payload: &[u8],
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<(), u32> {
        let word = |offset| -> Result<u16, u32> {
            Ok(u16::from_le_bytes(
                payload
                    .get(offset..offset + 2)
                    .ok_or(87_u32)?
                    .try_into()
                    .map_err(|_| 87_u32)?,
            ))
        };
        let signed =
            |offset| -> Result<i16, u32> { Ok(i16::from_le_bytes(word(offset)?.to_le_bytes())) };
        let scroll = crate::scraper_grid::Scroll {
            source: [signed(0)?, signed(2)?, signed(4)?, signed(6)?],
            clip: [signed(8)?, signed(10)?, signed(12)?, signed(14)?],
            destination: [signed(16)?, signed(18)?],
            character: word(20)?,
            attributes: word(22)?,
            width: word(24)?,
            height: word(26)?,
            top: word(28)?,
            left: word(30)?,
        };
        self.grid.scroll(terminal, scroll, |bytes| {
            crate::scraper::send(output, 0, bytes)
        })
    }
    fn answer_cursor(
        &self,
        record: &v7_hook::protocol::Record,
        terminal: &v7_vt::Terminal,
    ) -> Result<(), u32> {
        let (x, y) = terminal.cursor_position().map_err(|_| 87_u32)?;
        // The hook adds the native window top after this reply; place that window
        // where readers convert the row back to the VT row (see scraper_window).
        // Best effort: the reply stays correct for readers that subtract the top.
        if record.buffer == self.buffer {
            let _ = crate::scraper_window::settle(self.console, x, y);
        }
        let attributes = v7_backend_scraper::attributes::from_rendition(
            terminal.rendition().map_err(|_| 87_u32)?,
            &terminal.colors,
            self.defaults,
        );
        let packed = u64::from(x) | (u64::from(y) << 16) | (u64::from(attributes) << 32);
        self.endpoint
            .answer(record.buffer, record.sequence, packed)
            .map_err(|_| 109_u32)
    }
    pub(super) fn applied_mode(&mut self, barrier: Barrier) -> Result<(), u32> {
        *self
            .modes
            .get_mut(
                usize::try_from(barrier.buffer.checked_sub(1).ok_or(87_u32)?)
                    .map_err(|_| 87_u32)?,
            )
            .ok_or(87_u32)? = u32::try_from(barrier.value & 0xffff_ffff).map_err(|_| 87_u32)?;
        if barrier.value & 4 != 0 {
            if barrier.kind == v7_hook::protocol::Kind::ImplicitVt as u32 {
                self.implicit_buffer = Some(barrier.buffer);
            }
            self.ownership.streamed();
            self.track(barrier.process, barrier.buffer)?;
        } else {
            if self.implicit_buffer == Some(barrier.buffer) {
                self.implicit_buffer = None;
            }
            self.ownership.native_synchronized();
            self.handoff = false;
        }
        Ok(())
    }
    fn native_control(
        &mut self,
        kind: u32,
        payload: &[u8],
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<(), u32> {
        self.control.clear();
        let value = u64::from_le_bytes(payload.try_into().map_err(|_| 87_u32)?);
        match kind {
            9 => write!(
                self.control,
                "\x1b[{};{}H",
                ((value >> 16) & 0xffff) + 1,
                (value & 0xffff) + 1
            ),
            10 => {
                let size = u32::try_from(value & 0xffff_ffff).map_err(|_| 87_u32)?;
                let shape = if self.cursor_size == Some(size) {
                    0
                } else if size >= 50 {
                    2
                } else {
                    4
                };
                write!(
                    self.control,
                    "\x1b[{shape} q\x1b[?25{}",
                    if value >> 32 != 0 { 'h' } else { 'l' }
                )
            }
            11 => write!(
                self.control,
                "{}",
                v7_backend_scraper::attributes::Attributes {
                    value: u16::try_from(value).map_err(|_| 87_u32)?,
                    defaults: self.defaults
                }
            ),
            _ => return Err(87),
        }
        .map_err(|_| 8_u32)?;
        assert!(self.control.len() <= 256);
        terminal.write(self.control.as_bytes());
        crate::scraper::send(output, 0, self.control.as_bytes())
    }
    /// Make native row padding erased cells in the model and the UI before a VT reflow.
    pub(super) fn erase_trailing_blanks(
        &mut self,
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<(), u32> {
        self.grid
            .erase_trailing_blanks(terminal, |bytes| crate::scraper::send(output, 0, bytes))
    }
    /// The buffer whose ledger the agent's captures renew: its own primary, or
    /// none while it shows a buffer a program activated.
    fn shown(&self) -> Option<u64> {
        (!self.alternate).then_some(self.buffer)
    }
    /// Keep `buffer` native while the unhooked `child` lives.
    pub(super) fn lend(&mut self, buffer: u64, child: u32) {
        if child == 0 {
            // A live child's lend already covers these cells and keeps its lifetime.
            if !self.lent_to_live_child(buffer) {
                self.lent = Some((buffer, None));
            }
            return;
        }
        // SAFETY: Only synchronization access is requested; the handle pins the child's identity.
        let handle = unsafe {
            windows_sys::Win32::System::Threading::OpenProcess(
                windows_sys::Win32::System::Threading::PROCESS_SYNCHRONIZE,
                0,
                child,
            )
        };
        // A child that already exited needs no lend; its output is native already.
        self.lent = (!handle.is_null()).then(|| (buffer, Some(crate::windows::Handle(handle))));
    }
    fn lent_buffer(&self, buffer: u64) -> bool {
        self.lent.as_ref().is_some_and(|(lent, _)| *lent == buffer)
    }
    fn cell_lent(&self, buffer: u64) -> bool {
        self.lent
            .as_ref()
            .is_some_and(|(lent, child)| *lent == buffer && child.is_none())
    }
    /// The owner set its mode again: a cell lend ends with this barrier, which
    /// reads the native screen before VT owns the buffer.
    pub(super) fn end_cell_lend(&mut self, buffer: u64) {
        if self.cell_lent(buffer) {
            self.lent = None;
            self.endpoint.end_lend(buffer);
        }
    }
    /// The owner's VT mode barrier must not take `buffer` back from a live lent child.
    pub(super) fn lent_to_live_child(&self, buffer: u64) -> bool {
        self.lent
            .as_ref()
            .is_some_and(|(lent, child)| *lent == buffer && child.is_some())
            && !self.lent_exited()
    }
    fn lent_exited(&self) -> bool {
        self.lent
            .as_ref()
            .and_then(|(_, child)| child.as_ref())
            .is_some_and(|child| {
                // SAFETY: The synchronization handle stays owned until the lend ends.
                unsafe {
                    windows_sys::Win32::System::Threading::WaitForSingleObject(child.0, 0)
                        == windows_sys::Win32::Foundation::WAIT_OBJECT_0
                }
            })
    }
    /// The lent child's final screen was captured: later records apply as usual.
    pub(super) fn reclaimed(&mut self) {
        if let Some((buffer, _)) = self.lent.take() {
            self.endpoint.end_lend(buffer);
        }
        self.reclaim = false;
    }
    pub(super) fn answer_barrier(&self, barrier: Barrier, result: u32) -> Result<(), u32> {
        self.endpoint
            .answer(barrier.buffer, barrier.sequence, u64::from(result))
            .map_err(|_| 109_u32)
    }
    fn track(&mut self, pid: u32, buffer: u64) -> Result<(), u32> {
        if self
            .owners
            .iter()
            .any(|(p, b, _)| *p == pid && *b == buffer)
        {
            return Ok(());
        }
        if self.owners.len() == 256 {
            return Err(8);
        }
        // SAFETY: Only synchronization access is requested; the resulting handle pins process identity.
        let handle = unsafe {
            windows_sys::Win32::System::Threading::OpenProcess(
                windows_sys::Win32::System::Threading::PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if handle.is_null() {
            return Ok(());
        }
        self.owners
            .push((pid, buffer, crate::windows::Handle(handle)));
        Ok(())
    }
}
