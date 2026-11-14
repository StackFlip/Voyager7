//! Hook endpoint owned by the console agent. Ring data is drained before reconciliation.
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use v7_hook::{
    initialization::Initialization,
    injector::{self, Loaded},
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
}
pub(super) struct Hook {
    endpoint: Endpoint,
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
    pub(super) barrier: Option<Barrier>,
    pub(super) handoff: bool,
    pub(super) line_feeds: u64,
}
impl Hook {
    pub(super) fn inject(process: HANDLE, pid: u32, defaults: (u16, Option<u32>)) -> Option<Self> {
        let result = Self::start(process, pid, defaults);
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
    fn start(process: HANDLE, pid: u32, defaults: (u16, Option<u32>)) -> Result<Self, String> {
        let (endpoint, names) = Endpoint::listen().map_err(|e| format!("endpoint {e:?}"))?;
        endpoint.enable_legacy_activity();
        endpoint.enable_integration();
        endpoint.enable_legacy_credit();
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
            unsafe { injector::initialize(process, pid, &image.path, "v7-hook.dll", &config) }
                .map_err(|e| format!("injection {e:?}"))?;
        if loaded != Loaded::Acknowledged {
            return Err(format!("injection {loaded:?}"));
        }
        Ok(Self {
            endpoint,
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
            barrier: None,
            handoff: false,
            line_feeds: 0,
        })
    }
    pub(super) fn credit(&self) -> bool {
        self.endpoint.legacy_credit()
    }
    pub(super) fn pending_acquisition(&self) -> bool {
        self.endpoint.legacy_pending()
    }
    pub(super) fn acquire_native(
        &mut self,
        action: impl FnOnce(&mut v7_hook::legacy::Ledger) -> Result<bool, u32>,
    ) -> Result<Option<bool>, u32> {
        let buffer = self.endpoint.active_buffer().ok_or(87_u32)?;
        let vt = self.ownership.vt();
        let result = self
            .endpoint
            .try_legacy_call(buffer, |endpoint, ledger| {
                match if vt {
                    ledger.invalidate();
                    Ok(false)
                } else {
                    let started = v7_hook::perf::ticks();
                    let result = action(ledger);
                    endpoint.profile_add(
                        v7_hook::perf::ACQUIRE_TICKS,
                        v7_hook::perf::ticks().saturating_sub(started),
                    );
                    endpoint.profile_add(v7_hook::perf::ACQUISITIONS, 1);
                    result
                } {
                    Ok(changed) => {
                        endpoint.complete_legacy(buffer, 0)?;
                        Ok(Some(changed))
                    }
                    Err(1237) => {
                        endpoint.request_legacy(buffer)?;
                        Ok(None)
                    }
                    Err(error) => {
                        endpoint.complete_legacy(buffer, error)?;
                        Err(Error::OperatingSystem(error))
                    }
                }
            })
            .map_err(|error| match error {
                Error::OperatingSystem(code) => code,
                Error::Timeout => 1460,
                _ => 109,
            })?;
        if let Some(result) = result {
            Ok(result)
        } else {
            self.endpoint.profile_add(v7_hook::perf::ACQUIRE_BUSY, 1);
            // Ordinary polling must not force a synchronous producer stop on lock contention.
            // Exhausted credit already blocks producers until this acquisition succeeds.
            Ok(None)
        }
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
    pub(super) unsafe fn capture_held(
        &mut self,
        action: impl FnOnce(&mut v7_hook::legacy::Ledger) -> Result<bool, u32>,
    ) -> Result<bool, u32> {
        let buffer = self.endpoint.active_buffer().ok_or(87_u32)?;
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
        }
        Ok(())
    }
    pub(super) fn drain(
        &mut self,
        output: HANDLE,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<bool, u32> {
        if self.barrier.is_some() {
            return Ok(true);
        }
        let (mut dirty, line_feeds) = self.endpoint.take_legacy_activity();
        self.line_feeds = self.line_feeds.saturating_add(line_feeds);
        let mut empty = false;
        for _ in 0..256 {
            let record = match self.endpoint.receive(0) {
                Ok(Some(record)) => record,
                Ok(None) | Err(Error::Timeout) => {
                    empty = true;
                    break;
                }
                Err(_) => return Err(109),
            };
            dirty |= self.consume(&record, output, terminal)?;
            if self.barrier.is_some() {
                break;
            }
        }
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
        self.handoff |= self.ownership.reconcile(empty, !self.owners.is_empty());
        Ok(dirty || self.handoff)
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
            6 | 7 | 13 => {
                self.barrier = Some(Barrier {
                    kind: record.kind,
                    process: record.process,
                    buffer: record.buffer,
                    sequence: record.sequence,
                    value: if record.kind == 13 {
                        u64::from_le_bytes(payload.try_into().map_err(|_| 87_u32)?)
                    } else {
                        0
                    },
                });
            }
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
            self.ownership.streamed();
            self.track(barrier.process, barrier.buffer)?;
        } else {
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
