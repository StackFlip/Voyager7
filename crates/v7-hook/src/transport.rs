//! Windows shared queue. Kernel mutex abandonment provides producer recovery.
use crate::protocol::{Error as ProtocolError, Notice, Queue, Record, SLOT_COUNT};
use core::{
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicU32, AtomicU64, Ordering, fence},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
        WAIT_ABANDONED_0, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Security::SECURITY_ATTRIBUTES,
    System::{
        Memory::{
            CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
        },
        Threading::{
            CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, GetCurrentProcessId, INFINITE,
            MUTEX_MODIFY_STATE, OpenEventW, OpenMutexW, OpenProcess, PROCESS_SYNCHRONIZE,
            ReleaseMutex, ResetEvent, SetEvent, WaitForMultipleObjects,
        },
    },
};

type SharedQueue = Queue<SLOT_COUNT>;
/// Replayable text waiting for the listener. A quarter MiB holds many frames of the fastest writer.
pub const TEXT_BYTES: usize = 262_144;
/// State every trusted legacy write touches. Page aligned and led by the hot
/// fields, so a write through a low-numbered buffer stays within one page of it:
/// after each switch to conhost and back the writer returns to cold translations.
#[repr(C, align(4096))]
struct Calls {
    call_lock: crate::shared_lock::Metadata,
    acquisition: AtomicU32,
    paused: AtomicU32,
    acquisition_error: AtomicU32,
    reserved: u32,
    /// Bytes published by the producer that owns the call lock.
    text_head: AtomicU64,
    /// Bytes consumed by the listener.
    text_tail: AtomicU64,
    ledgers: [crate::legacy::Ledger; crate::modes::BUFFER_COUNT],
}
#[repr(C)]
struct Layout {
    queue: SharedQueue,
    calls: Calls,
    modes: crate::modes::Modes,
    lock: crate::shared_lock::Metadata,
    epochs: [AtomicU64; crate::modes::BUFFER_COUNT],
    profile: [AtomicU64; crate::perf::COUNT],
    text: [u8; TEXT_BYTES],
}

/// Transport failures trigger scraper fallback, never a successful VT write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    OperatingSystem(u32),
    Protocol(ProtocolError),
    ListenerGone,
    InvalidName,
    NameCollision,
    Timeout,
    WrongRole,
}

/// Session names are UTF-16, NUL terminated and distinct for each kernel object.
/// The agent must generate a fresh unpredictable session identifier.
#[derive(Debug)]
pub struct Names<'a> {
    pub mapping: &'a [u16],
    pub mutex: &'a [u16],
    pub data: &'a [u16],
    pub capacity: &'a [u16],
}

/// One producer or listener endpoint. No references into shared memory escape it.
#[derive(Debug)]
pub struct Endpoint {
    mapping: HANDLE,
    mutex: HANDLE,
    data: HANDLE,
    query: HANDLE,
    capacity: HANDLE,
    listener_process: HANDLE,
    queue: *mut SharedQueue,
    modes: *mut crate::modes::Modes,
    listener: bool,
    lock: Option<crate::shared_lock::SharedLock>,
    metadata: *mut crate::shared_lock::Metadata,
    call_metadata: *mut crate::shared_lock::Metadata,
    call_lock: Option<crate::shared_lock::SharedLock>,
    ledgers: *mut crate::legacy::Ledger,
    call_recoveries: u64,
    acquisition: *mut AtomicU32,
    acquisition_error: *mut AtomicU32,
    epochs: *mut AtomicU64,
    profile: *mut AtomicU64,
    acquisition_event: HANDLE,
    paused: *mut AtomicU32,
    run_event: HANDLE,
    text_head: *mut AtomicU64,
    text_tail: *mut AtomicU64,
    text: *mut u8,
}

impl Endpoint {
    /// Record a diagnostic counter only in explicitly instrumented builds.
    #[inline]
    pub fn profile_add(&self, index: usize, value: u64) {
        #[cfg(feature = "profiling")]
        if index < crate::perf::COUNT {
            // SAFETY: The initialized mapped atomic array lives for this endpoint.
            unsafe {
                (*self.profile.add(index)).fetch_add(value, Ordering::Relaxed);
            }
        }
        #[cfg(not(feature = "profiling"))]
        let _ = (self, index, value);
    }
    /// Return an approximate concurrent diagnostic snapshot.
    #[must_use]
    pub fn profile_snapshot(&self) -> [u64; crate::perf::COUNT] {
        core::array::from_fn(|index| {
            // SAFETY: The initialized mapped atomic array lives for this endpoint.
            unsafe { (*self.profile.add(index)).load(Ordering::Relaxed) }
        })
    }
    /// Atomically arm idle wakes and recheck queued work under the publication lock.
    /// # Errors
    /// Returns queue/event failures. Rechecking prevents a producer racing the arm from losing a wake.
    pub fn arm_notifications(&mut self, armed: bool) -> Result<(), Error> {
        // SAFETY: Mapped atomic registry has endpoint lifetime.
        unsafe {
            (*self.modes).arm(armed);
        }
        if armed {
            let data = self.data;
            let modes = self.modes;
            let text = self.text_pending();
            self.with_queue(|queue| {
                // SAFETY: Mode counters are disjoint mapped atomics.
                if text || !queue.is_empty() || unsafe { (*modes).legacy_pending() } {
                    // SAFETY: Live endpoint-owned event; producer commits under this same lock.
                    if unsafe { SetEvent(data) } == 0 {
                        return Err(os_error());
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    /// Enable model queries and native API control records for an integrated scraper.
    pub fn enable_integration(&self) {
        // SAFETY: The registry is mapped for this endpoint's lifetime.
        unsafe {
            (*self.modes).enable_integration();
        }
    }
    #[must_use]
    pub fn integrated(&self) -> bool {
        // SAFETY: Feature flags are disjoint mapped atomics.
        unsafe { (*self.modes).integrated() }
    }
    /// Enable row-credit backpressure after the listener has installed its acquisition handler.
    pub fn enable_legacy_credit(&self) {
        // SAFETY: Feature flags are mapped atomics.
        unsafe {
            (*self.modes).enable_credit();
        }
    }
    #[must_use]
    pub fn legacy_credit(&self) -> bool {
        // SAFETY: Feature flags stay mapped for this endpoint's lifetime.
        unsafe { (*self.modes).credit() }
    }
    /// Enable allocation-free legacy activity counters for this listener.
    pub fn enable_legacy_activity(&self) {
        // SAFETY: Registry storage is mapped and all fields are atomic.
        unsafe {
            (*self.modes).enable_legacy();
        }
    }
    /// Consume activity independently of ring records. LF remains an activity count.
    #[must_use]
    pub fn take_legacy_activity(&self) -> (bool, u64) {
        // SAFETY: The scraper owns the sole listener; registry storage stays mapped.
        unsafe { (*self.modes).take_legacy() }
    }
    /// Room left for the producer that owns the call lock.
    #[must_use]
    pub fn text_free(&self) -> usize {
        // SAFETY: Both cursors are mapped atomics for this endpoint's lifetime.
        let used = unsafe {
            (*self.text_head)
                .load(Ordering::Relaxed)
                .wrapping_sub((*self.text_tail).load(Ordering::Acquire))
        };
        TEXT_BYTES.saturating_sub(usize::try_from(used).unwrap_or(TEXT_BYTES))
    }
    #[must_use]
    pub fn text_pending(&self) -> bool {
        // SAFETY: Both cursors are mapped atomics for this endpoint's lifetime.
        unsafe {
            (*self.text_head).load(Ordering::Acquire) != (*self.text_tail).load(Ordering::Acquire)
        }
    }
    /// Publish replayable text already accepted by the native console, then wake an armed listener.
    /// # Safety
    /// The caller owns the call lock, which makes it the only producer.
    /// # Errors
    /// Returns `Full` without publishing if the text does not fit, or an event failure.
    pub unsafe fn publish_text<T: Copy>(
        &mut self,
        units: &[T],
        narrow: fn(T) -> u8,
    ) -> Result<(), Error> {
        if units.len() > self.text_free() {
            return Err(Error::Protocol(ProtocolError::Full));
        }
        // SAFETY: Bytes at and after head are unread until the Release store below;
        // every index is reduced into the mapped TEXT_BYTES region.
        unsafe {
            let head = (*self.text_head).load(Ordering::Relaxed);
            let mut index = usize::try_from(head % TEXT_BYTES as u64).unwrap_or(0);
            for unit in units {
                self.text.add(index).write(narrow(*unit));
                index += 1;
                if index == TEXT_BYTES {
                    index = 0;
                }
            }
            (*self.text_head).store(head.wrapping_add(units.len() as u64), Ordering::Release);
            // The locked exchange orders this publication against the listener's arm-then-recheck.
            if (*self.modes).wake(true, false) && SetEvent(self.data) == 0 {
                return Err(os_error());
            }
        }
        Ok(())
    }
    /// Move published text to the listener's own storage. Single consumer.
    pub fn take_text(&mut self, output: &mut [u8]) -> usize {
        if !self.listener {
            return 0;
        }
        // SAFETY: Bytes before head were completely written before its Release store,
        // and the producer never rewrites them until tail advances past them.
        unsafe {
            let tail = (*self.text_tail).load(Ordering::Relaxed);
            let head = (*self.text_head).load(Ordering::Acquire);
            let available = usize::try_from(head.wrapping_sub(tail)).unwrap_or(usize::MAX);
            // A cursor outside the ring is corruption; resynchronize rather than replay garbage.
            if available > TEXT_BYTES {
                (*self.text_tail).store(head, Ordering::Release);
                return 0;
            }
            let count = available.min(output.len());
            let mut index = usize::try_from(tail % TEXT_BYTES as u64).unwrap_or(0);
            for byte in output.iter_mut().take(count) {
                *byte = self.text.add(index).read();
                index += 1;
                if index == TEXT_BYTES {
                    index = 0;
                }
            }
            (*self.text_tail).store(tail.wrapping_add(count as u64), Ordering::Release);
            count
        }
    }
    /// Borrow the ring activity event for a listener wait set. The endpoint owns it.
    #[must_use]
    pub fn data_event(&self) -> HANDLE {
        self.data
    }

    /// Create a user-only listener with fresh random names in the current session.
    /// # Errors
    /// Returns security, random provider, or kernel-object errors.
    pub fn listen() -> Result<(Self, crate::session::SessionNames), Error> {
        let security = crate::security::UserSecurity::current().map_err(Error::OperatingSystem)?;
        let names = crate::session::SessionNames::generate()?;
        // SAFETY: The descriptor permits only the current user and names contain fresh 128-bit randomness.
        let endpoint = unsafe {
            Self::create(
                &names.names(),
                &security.attributes(),
                GetCurrentProcessId(),
            )?
        };
        Ok((endpoint, names))
    }
    /// Create a listener with an explicitly user-limited DACL.
    /// # Safety
    /// The security attributes must contain a valid descriptor whose DACL allows
    /// only the owning user. All names must be unique to this session. `listener_pid`
    /// identifies the caller, whose lifetime producers monitor.
    /// # Errors
    /// Returns invalid-name, collision, mapping, or kernel-object errors.
    pub unsafe fn create(
        names: &Names<'_>,
        security: &SECURITY_ATTRIBUTES,
        listener_pid: u32,
    ) -> Result<Self, Error> {
        validate_names(names)?;
        let mut endpoint = Self::empty(true);
        // SAFETY: Caller guarantees security descriptor validity; names are terminated.
        unsafe {
            endpoint.mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                security,
                PAGE_READWRITE,
                0,
                u32::try_from(size_of::<Layout>())
                    .map_err(|_| Error::Protocol(ProtocolError::Oversized))?,
                names.mapping.as_ptr(),
            );
            check_created(endpoint.mapping)?;
            endpoint.mutex = CreateMutexW(security, 1, names.mutex.as_ptr());
            check_created(endpoint.mutex)?;
            endpoint.run_event =
                CreateEventW(security, 1, 1, derived_name(names, "-run")?.as_ptr());
            check_created(endpoint.run_event)?;
            endpoint.acquisition_event =
                CreateEventW(security, 1, 1, derived_name(names, "-acquire")?.as_ptr());
            check_created(endpoint.acquisition_event)?;
            endpoint.query = CreateEventW(security, 0, 0, derived_name(names, "-query")?.as_ptr());
            check_created(endpoint.query)?;
            endpoint.data = CreateEventW(security, 0, 0, names.data.as_ptr());
            check_created(endpoint.data)?;
            endpoint.capacity = CreateEventW(security, 1, 1, names.capacity.as_ptr());
            check_created(endpoint.capacity)?;
            endpoint.listener_process = OpenProcess(PROCESS_SYNCHRONIZE, 0, listener_pid);
            check_handle(endpoint.listener_process)?;
            endpoint.map()?;
            // Mapping is new, zero-filled, correctly aligned, and privately locked.
            (*endpoint.queue).initialize();
            core::ptr::write(endpoint.acquisition, AtomicU32::new(0));
            core::ptr::write(endpoint.paused, AtomicU32::new(0));
            core::ptr::write(endpoint.acquisition_error, AtomicU32::new(0));
            core::ptr::write(endpoint.text_head, AtomicU64::new(0));
            core::ptr::write(endpoint.text_tail, AtomicU64::new(0));
            for index in 0..crate::modes::BUFFER_COUNT {
                core::ptr::write(endpoint.epochs.add(index), AtomicU64::new(0));
            }
            for index in 0..crate::perf::COUNT {
                core::ptr::write(endpoint.profile.add(index), AtomicU64::new(0));
            }
            // Mode atomics have a valid zero representation in this new, privately owned mapping.
            core::ptr::write(endpoint.modes, crate::modes::Modes::new());
            core::ptr::write(endpoint.metadata, crate::shared_lock::Metadata::new());
            core::ptr::write(endpoint.call_metadata, crate::shared_lock::Metadata::new());
            for index in 0..crate::modes::BUFFER_COUNT {
                core::ptr::write(endpoint.ledgers.add(index), crate::legacy::Ledger::new());
            }
            endpoint.call_lock = Some(crate::shared_lock::SharedLock::new(
                endpoint.call_metadata,
                endpoint.listener_process,
                &call_name(names)?,
                true,
            )?);
            endpoint.lock = Some(crate::shared_lock::SharedLock::new(
                endpoint.metadata,
                endpoint.listener_process,
                names.mapping,
                true,
            )?);
            fence(Ordering::Release);
            if ReleaseMutex(endpoint.mutex) == 0 {
                return Err(os_error());
            }
        }
        Ok(endpoint)
    }

    /// Open an existing session without creating substitute objects on failure.
    /// # Errors
    /// Returns OS, name, or incompatible-protocol failures.
    pub fn open(names: &Names<'_>, listener_pid: u32) -> Result<Self, Error> {
        validate_names(names)?;
        let mut endpoint = Self::empty(false);
        // SAFETY: Names are validated NUL-terminated slices, output handles are owned here.
        unsafe {
            endpoint.mapping = OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, names.mapping.as_ptr());
            check_handle(endpoint.mapping)?;
            endpoint.mutex = OpenMutexW(
                PROCESS_SYNCHRONIZE | MUTEX_MODIFY_STATE,
                0,
                names.mutex.as_ptr(),
            );
            check_handle(endpoint.mutex)?;
            endpoint.run_event = OpenEventW(
                PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE,
                0,
                derived_name(names, "-run")?.as_ptr(),
            );
            check_handle(endpoint.run_event)?;
            endpoint.acquisition_event = OpenEventW(
                PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE,
                0,
                derived_name(names, "-acquire")?.as_ptr(),
            );
            check_handle(endpoint.acquisition_event)?;
            endpoint.query = OpenEventW(
                PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE,
                0,
                derived_name(names, "-query")?.as_ptr(),
            );
            check_handle(endpoint.query)?;
            endpoint.data = OpenEventW(
                PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE,
                0,
                names.data.as_ptr(),
            );
            check_handle(endpoint.data)?;
            endpoint.capacity = OpenEventW(
                PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE,
                0,
                names.capacity.as_ptr(),
            );
            check_handle(endpoint.capacity)?;
            endpoint.listener_process = OpenProcess(PROCESS_SYNCHRONIZE, 0, listener_pid);
            check_handle(endpoint.listener_process)?;
            endpoint.map()?;
        }
        endpoint.check_version()?;
        endpoint.lock = Some(crate::shared_lock::SharedLock::new(
            endpoint.metadata,
            endpoint.listener_process,
            names.mapping,
            false,
        )?);
        endpoint.call_lock = Some(crate::shared_lock::SharedLock::new(
            endpoint.call_metadata,
            endpoint.listener_process,
            &call_name(names)?,
            false,
        )?);
        endpoint.with_queue(|queue| queue.validate().map_err(Error::Protocol))?;
        Ok(endpoint)
    }

    fn check_version(&self) -> Result<(), Error> {
        // The initial kernel mutex publishes the immutable header before any shared-lock
        // metadata is interpreted. A stale layout must not drive the ownership algorithm.
        self.wait(self.mutex, 10000)?;
        // SAFETY: Every supported mapping starts with a repr(C) u32 version. Initialization
        // owns this mutex; after publication the version never changes in production.
        let version = unsafe { core::ptr::read_volatile(self.queue.cast::<u32>()) };
        // SAFETY: The wait acquired the initial publication mutex.
        if unsafe { ReleaseMutex(self.mutex) } == 0 {
            return Err(os_error());
        }
        if version != crate::protocol::VERSION {
            return Err(Error::Protocol(ProtocolError::Corrupt));
        }
        Ok(())
    }

    fn empty(listener: bool) -> Self {
        Self {
            mapping: null_mut(),
            mutex: null_mut(),
            data: null_mut(),
            query: null_mut(),
            capacity: null_mut(),
            listener_process: null_mut(),
            queue: null_mut(),
            modes: null_mut(),
            listener,
            lock: None,
            metadata: null_mut(),
            call_metadata: null_mut(),
            call_lock: None,
            ledgers: null_mut(),
            call_recoveries: 0,
            acquisition: null_mut(),
            acquisition_error: null_mut(),
            epochs: null_mut(),
            profile: null_mut(),
            acquisition_event: null_mut(),
            paused: null_mut(),
            run_event: null_mut(),
            text_head: null_mut(),
            text_tail: null_mut(),
            text: null_mut(),
        }
    }

    unsafe fn map(&mut self) -> Result<(), Error> {
        // SAFETY: Mapping handle is owned; explicit size prevents mapping a smaller foreign layout.
        let layout: *mut Layout =
            unsafe { MapViewOfFile(self.mapping, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Layout>()) }
                .Value
                .cast();
        if layout.is_null() {
            return Err(os_error());
        }
        // SAFETY: The mapping covers Layout; queue and mode accesses use disjoint fields.
        unsafe {
            self.queue = core::ptr::addr_of_mut!((*layout).queue);
            self.modes = core::ptr::addr_of_mut!((*layout).modes);
            self.metadata = core::ptr::addr_of_mut!((*layout).lock);
            self.call_metadata = core::ptr::addr_of_mut!((*layout).calls.call_lock);
            self.ledgers = core::ptr::addr_of_mut!((*layout).calls.ledgers).cast();
            self.acquisition = core::ptr::addr_of_mut!((*layout).calls.acquisition);
            self.paused = core::ptr::addr_of_mut!((*layout).calls.paused);
            self.acquisition_error = core::ptr::addr_of_mut!((*layout).calls.acquisition_error);
            self.epochs = core::ptr::addr_of_mut!((*layout).epochs).cast();
            self.profile = core::ptr::addr_of_mut!((*layout).profile).cast();
            self.text_head = core::ptr::addr_of_mut!((*layout).calls.text_head);
            self.text_tail = core::ptr::addr_of_mut!((*layout).calls.text_tail);
            self.text = core::ptr::addr_of_mut!((*layout).text).cast();
        }
        Ok(())
    }

    /// Allocate a session-wide buffer identity at handle validation time.
    #[must_use]
    pub fn allocate_buffer(&self) -> Option<u64> {
        // SAFETY: This disjoint mapped field contains only process-shared atomics.
        unsafe { (*self.modes).allocate() }
    }
    /// Observe a shared mode without probing conhost or taking a kernel mutex.
    #[must_use]
    pub fn buffer_mode(&self, identity: u64) -> Option<bool> {
        // SAFETY: Mode entries are atomic and never reclaimed while this mapping is owned.
        unsafe { (*self.modes).get(identity) }
    }
    #[must_use]
    pub fn output_vt(&self, identity: u64) -> Option<bool> {
        // SAFETY: Mode entries stay mapped and contain only atomics.
        unsafe { (*self.modes).output_vt(identity) }
    }

    /// Publish the session output policy before starting any producers.
    pub fn apply_output(&self, output: crate::modes::Output) {
        // SAFETY: The feature word is atomic and mapped for the lifetime of the endpoint.
        unsafe { (*self.modes).apply(output) }
    }

    /// `v7-win7-vt = false`: producers never take VT ownership.
    #[must_use]
    pub fn scrape_only(&self) -> bool {
        // SAFETY: The feature word is atomic and mapped for the lifetime of the endpoint.
        unsafe { (*self.modes).scrape_only() }
    }

    #[must_use]
    pub fn implicit_vt(&self) -> bool {
        // SAFETY: The feature word is atomic and mapped for the lifetime of the endpoint.
        unsafe { (*self.modes).implicit_vt() }
    }

    fn activate_implicit_vt(&self, identity: u64) -> bool {
        // SAFETY: Mode entries stay mapped and contain only atomics.
        unsafe { (*self.modes).activate_implicit_vt(identity) }
    }

    /// Transfer the current native console state before forwarding an implicit VT write.
    /// # Errors
    /// Returns a listener error, transport failure or timeout.
    pub fn begin_implicit_vt(&mut self, buffer: u64) -> Result<(), Error> {
        let result = self.request(&Self::barrier(crate::protocol::Kind::ImplicitVt, buffer))?;
        if result != 0 {
            return Err(Error::OperatingSystem(u32::try_from(result).unwrap_or(13)));
        }
        if !self.activate_implicit_vt(buffer) {
            return Err(Error::OperatingSystem(13));
        }
        Ok(())
    }

    /// Flush VT and seed conhost before `child`, which cannot attach to the hook,
    /// writes native cells (0: a write through a handle the hook never saw).
    /// # Errors
    /// Returns a listener error, transport failure or timeout.
    pub fn restore_native_output(&mut self, buffer: u64, child: u32) -> Result<(), Error> {
        self.serialize_call(|endpoint| {
            // SAFETY: Mode entries stay mapped and contain only atomics.
            let handoff = unsafe {
                if child == 0 {
                    (*endpoint.modes).native_cells(buffer)
                } else {
                    (*endpoint.modes).unhooked_child(buffer)
                }
            };
            match handoff {
                crate::modes::Handoff::Keep => {}
                crate::modes::Handoff::Implicit => {
                    endpoint.mode_applied(buffer, 0, 0)?;
                    // SAFETY: The validated buffer entry is mapped for the lifetime of the endpoint.
                    unsafe { (*endpoint.modes).clear_implicit_vt(buffer) };
                }
                crate::modes::Handoff::Lend => {
                    // SAFETY: Mode entries stay mapped and contain only atomics.
                    let _ = unsafe { (*endpoint.modes).lend(buffer) };
                    endpoint.lend_output(buffer, child)?;
                    // An implicit stream that also ran on it has ended with the lend.
                    // SAFETY: The validated buffer entry is mapped for the lifetime of the endpoint.
                    unsafe { (*endpoint.modes).clear_implicit_vt(buffer) };
                }
            }
            Ok(())
        })
    }
    /// Hand an explicitly VT-owned buffer to native output for the lifetime of
    /// `child`, which the hook cannot attach to. The requested mode stays, so the
    /// owner's own writes still convert; the listener keeps the buffer native
    /// while `child` lives, whatever mode barriers the owner sends meanwhile.
    fn lend_output(&mut self, buffer: u64, child: u32) -> Result<(), Error> {
        let mut record = Self::barrier(crate::protocol::Kind::OutputMode, buffer);
        record.length = 12;
        record
            .data
            .get_mut(8..12)
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .copy_from_slice(&child.to_le_bytes());
        let result = self.request(&record)?;
        if result == 0 {
            Ok(())
        } else {
            Err(Error::OperatingSystem(u32::try_from(result).unwrap_or(13)))
        }
    }

    /// What a native cell write on this buffer needs first; see `Modes::native_cells`.
    #[must_use]
    pub fn native_cells(&self, identity: u64) -> crate::modes::Handoff {
        // SAFETY: Mode entries stay mapped and contain only atomics.
        unsafe { (*self.modes).native_cells(identity) }
    }
    /// The listener took a lent buffer back for VT: cell writes lend it again.
    pub fn end_lend(&self, identity: u64) {
        // SAFETY: Mode entries stay mapped and contain only atomics.
        unsafe { (*self.modes).end_lend(identity) }
    }
    #[must_use]
    pub fn implicit_active(&self, identity: u64) -> bool {
        // SAFETY: Mode entries stay mapped and contain only atomics.
        unsafe { (*self.modes).implicit_active(identity) }
    }

    /// Publish an output buffer's virtual mode to all attached producers.
    #[must_use]
    pub fn set_buffer_mode(&self, identity: u64, enabled: bool) -> bool {
        // SAFETY: The shared integer mode entry is updated atomically.
        unsafe { (*self.modes).set(identity, enabled) }
    }

    /// Set the delayed-wrap bit after enabling the shared VT mode.
    pub fn set_output_mode(&self, identity: u64, enabled: bool, no_return: bool) -> bool {
        // SAFETY: Disjoint registry fields are atomic for the mapping lifetime.
        unsafe { (*self.modes).set_options(identity, enabled, no_return) }
    }
    #[must_use]
    pub fn no_return(&self, identity: u64) -> bool {
        // SAFETY: Disjoint registry fields are atomic for the mapping lifetime.
        unsafe { (*self.modes).no_return(identity) }
    }

    /// Return the listener's known active console buffer identity.
    #[must_use]
    pub fn active_buffer(&self) -> Option<u64> {
        // SAFETY: This separate mapped registry contains only atomic integer fields.
        unsafe { (*self.modes).active() }
    }
    /// Whether this process replaced the most recent native console reader.
    pub fn claim_reader(&self, process: u32) -> bool {
        // SAFETY: The process id slot is a mapped atomic for this endpoint's lifetime.
        unsafe { (*self.modes).claim_reader(process) }
    }
    /// Publish a successful native active-buffer switch.
    #[must_use]
    pub fn set_active_buffer(&self, identity: u64) -> bool {
        // SAFETY: The mode registry atomically validates and publishes the identity.
        unsafe { (*self.modes).set_active(identity) }
    }

    fn with_queue<T>(
        &mut self,
        action: impl FnOnce(&mut SharedQueue) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let token = self.enter_queue()?;
        // SAFETY: The mapped queue is exclusive until leave_queue releases this token.
        let result = action(unsafe { &mut *self.queue });
        self.leave_queue(token)?;
        result
    }
    #[inline(never)]
    fn enter_queue(&self) -> Result<u64, Error> {
        let token = self
            .lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .acquire()?;
        fence(Ordering::Acquire);
        Ok(token)
    }
    #[inline(never)]
    fn leave_queue(&self, token: u64) -> Result<(), Error> {
        fence(Ordering::Release);
        self.lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .release(token)
    }

    fn wait(&self, object: HANDLE, timeout_ms: u32) -> Result<(), Error> {
        let handles = [self.listener_process, object];
        // Listener death wins even if capacity is simultaneously signaled.
        // SAFETY: Both handles are live and the array has the declared length.
        let wait = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout_ms) };
        match wait {
            WAIT_OBJECT_0 => Err(Error::ListenerGone),
            value if value == WAIT_OBJECT_0 + 1 || value == WAIT_ABANDONED_0 + 1 => Ok(()),
            WAIT_TIMEOUT => Err(Error::Timeout),
            _ => Err(os_error()),
        }
    }

    /// Complete a cursor barrier from the single authoritative terminal state.
    /// # Errors
    /// Returns invalid-buffer or event failures.
    pub fn answer(&self, buffer: u64, sequence: u64, position: u64) -> Result<(), Error> {
        // SAFETY: Registry storage is disjoint and all fields are atomic.
        if !unsafe { (*self.modes).answer(buffer, sequence, position) } {
            return Err(Error::Protocol(ProtocolError::Corrupt));
        }
        // SAFETY: The endpoint owns this auto-reset response event.
        if unsafe { SetEvent(self.query) } == 0 {
            return Err(os_error());
        }
        Ok(())
    }
    /// Order a query after all earlier VT calls across all writers, then wait for its answer.
    /// # Errors
    /// Returns transport failure, listener death, or a bounded response timeout.
    pub fn query(&mut self, buffer: u64) -> Result<u64, Error> {
        self.serialize_call(|endpoint| {
            endpoint.request(&Self::barrier(crate::protocol::Kind::CursorQuery, buffer))
        })
    }
    /// Query after ordered output while the caller already owns the call lock.
    /// # Safety
    /// Caller holds this endpoint's exclusive call lock until the response completes.
    /// # Errors
    /// Returns explicit transport failure, listener death, or bounded response timeout.
    pub unsafe fn query_held(&mut self, buffer: u64) -> Result<u64, Error> {
        self.request(&Self::barrier(crate::protocol::Kind::CursorQuery, buffer))
    }
    fn barrier(kind: crate::protocol::Kind, buffer: u64) -> Record {
        let mut record = Record::empty(kind);
        record.buffer = buffer;
        // SAFETY: This process exists throughout the call.
        record.process = unsafe { GetCurrentProcessId() };
        record
    }
    fn request(&mut self, barrier: &Record) -> Result<u64, Error> {
        let buffer = barrier.buffer;
        // One deadline covers capacity, stale response events and the actual response.
        // SAFETY: This monotonic system clock is always available on Windows 7.
        let started = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
        let sequence =
            self.publish_until(Some(started + 1000), true, |queue| queue.push(*barrier))?;
        // One producer owns the call mutex, so no other query can consume this event.
        for _ in 0..257 {
            // SAFETY: Atomic response fields remain mapped for this endpoint's lifetime.
            if let Some(position) = unsafe { (*self.modes).answered(buffer, sequence) } {
                return Ok(position);
            }
            // SAFETY: GetTickCount64 has no preconditions.
            let elapsed =
                unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
                    .saturating_sub(started);
            if elapsed >= 1000 {
                return Err(Error::Timeout);
            }
            self.wait(self.query, u32::try_from(1000 - elapsed).unwrap_or(1))?;
        }
        Err(Error::Timeout)
    }
    /// Move the native echo origin to the ordered VT cursor, then establish a baseline.
    /// # Errors
    /// Returns transport/cursor movement failure; the caller must not begin stale echo.
    pub fn begin_echo(
        &mut self,
        buffer: u64,
        move_cursor: impl FnOnce(u64) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.serialize_call(|endpoint| {
            let position =
                endpoint.request(&Self::barrier(crate::protocol::Kind::CursorQuery, buffer))?;
            move_cursor(position)?;
            let result =
                endpoint.request(&Self::barrier(crate::protocol::Kind::EchoBegin, buffer))?;
            if result == 0 {
                Ok(())
            } else {
                Err(Error::OperatingSystem(u32::try_from(result).unwrap_or(13)))
            }
        })
    }
    /// Order a final native echo acquisition before later VT writes.
    /// # Errors
    /// Returns listener death, explicit rejection or a bounded timeout.
    pub fn end_echo(&mut self, buffer: u64) -> Result<(), Error> {
        self.serialize_call(|endpoint| {
            let result =
                endpoint.request(&Self::barrier(crate::protocol::Kind::EchoEnd, buffer))?;
            if result == 0 {
                Ok(())
            } else {
                Err(Error::OperatingSystem(u32::try_from(result).unwrap_or(13)))
            }
        })
    }

    /// Complete an output-mode transition while the caller owns `serialize_call`.
    /// # Errors
    /// Returns an explicit backend error or bounded barrier timeout.
    pub fn mode_applied(&mut self, buffer: u64, mode: u32, attributes: u16) -> Result<(), Error> {
        let mut record = Self::barrier(crate::protocol::Kind::OutputMode, buffer);
        record.length = 8;
        record
            .data
            .get_mut(..4)
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .copy_from_slice(&mode.to_le_bytes());
        record
            .data
            .get_mut(4..6)
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .copy_from_slice(&attributes.to_le_bytes());
        let result = self.request(&record)?;
        if result == 0 {
            Ok(())
        } else {
            Err(Error::OperatingSystem(u32::try_from(result).unwrap_or(13)))
        }
    }
    /// Number of abandoned queue owners recovered in this session.
    #[must_use]
    pub fn recovered_writers(&self) -> u64 {
        self.lock
            .as_ref()
            .map_or(0, crate::shared_lock::SharedLock::recoveries)
    }

    /// Read occupancy under the real ownership lock for guest fault-test synchronization.
    /// # Errors
    /// Returns transport/queue failures.
    pub fn queued_records(&mut self) -> Result<u64, Error> {
        self.with_queue(|queue| queue.len().map_err(Error::Protocol))
    }

    /// Invalidate an otherwise unused test listener before opening a second endpoint.
    /// # Errors
    /// Returns ownership failures. The caller must not publish this test mapping afterward.
    #[cfg(feature = "fault-tests")]
    pub fn invalidate_version_for_test(&mut self) -> Result<(), Error> {
        self.with_queue(|queue| {
            queue.invalidate_version_for_test();
            Ok(())
        })
    }

    /// Exit this disposable test process while owning the queue mutex and an unpublished slot.
    /// # Errors
    /// Returns validation/OS errors before the intentional process exit.
    #[cfg(feature = "fault-tests")]
    pub fn abandon_for_test(&mut self) -> Result<core::convert::Infallible, Error> {
        let _token = self
            .lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .acquire()?;
        // SAFETY: Exclusive queue ownership was acquired above; process exit deliberately abandons it.
        unsafe {
            (*self.queue).stage_for_test().map_err(Error::Protocol)?;
            windows_sys::Win32::System::Threading::ExitProcess(0)
        }
    }

    /// Serialize an entire multi-record API call across all session producers.
    /// # Errors
    /// Returns listener/OS errors or the callback's transport error. Abandoned owners
    /// leave only committed chunks, never queue reservations.
    pub fn serialize_call<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let token = self.enter_call()?;
        let result = action(self);
        self.leave_call(token)?;
        result
    }
    #[inline(never)]
    fn leave_call(&self, token: u64) -> Result<(), Error> {
        self.call_lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .release(token)
    }
    #[inline(never)]
    fn enter_call(&mut self) -> Result<u64, Error> {
        for _ in 0..64 {
            let lock_start = crate::perf::ticks();
            let contentions = self
                .call_lock
                .as_ref()
                .map_or(0, crate::shared_lock::SharedLock::contentions);
            let token = self
                .call_lock
                .as_ref()
                .ok_or(Error::Protocol(ProtocolError::Corrupt))?
                .acquire()?;
            self.profile_add(
                crate::perf::CALL_LOCK_TICKS,
                crate::perf::ticks().saturating_sub(lock_start),
            );
            self.profile_add(
                crate::perf::CALL_CONTENTIONS,
                self.call_lock
                    .as_ref()
                    .map_or(0, crate::shared_lock::SharedLock::contentions)
                    .saturating_sub(contentions),
            );
            // SAFETY: These atomics stay mapped and are independent of the call-lock protected ledger.
            let (pending, error, paused) = unsafe {
                (
                    (*self.acquisition).load(Ordering::Acquire),
                    (*self.acquisition_error).load(Ordering::Acquire),
                    (*self.paused).load(Ordering::Acquire) != 0,
                )
            };
            if !self.listener && (pending != 0 || error != 0 || paused) {
                self.call_lock
                    .as_ref()
                    .ok_or(Error::Protocol(ProtocolError::Corrupt))?
                    .release(token)?;
                if error != 0 {
                    return Err(Error::OperatingSystem(error));
                }
                if paused {
                    // A resize barrier lasts as long as the user keeps dragging the window.
                    match self.wait(self.run_event, 1000) {
                        Ok(()) | Err(Error::Timeout) => {}
                        Err(error) => return Err(error),
                    }
                } else {
                    let wait_start = crate::perf::ticks();
                    self.profile_add(crate::perf::CREDIT_WAITS, 1);
                    let acquired = self.acquire_legacy(u64::from(pending));
                    self.profile_add(
                        crate::perf::CREDIT_WAIT_TICKS,
                        crate::perf::ticks().saturating_sub(wait_start),
                    );
                    // A live listener that is merely slow (its window is being dragged,
                    // its pipe is full) must stall output like any busy terminal, not
                    // fail the write. Only this loop's bound turns into a timeout.
                    match acquired {
                        Ok(()) | Err(Error::Timeout) => {}
                        Err(error) => return Err(error),
                    }
                }
                continue;
            }
            self.recover_calls();
            return Ok(token);
        }
        Err(Error::Timeout)
    }
    /// Acquire a stable native snapshot without waiting behind a producer.
    /// # Errors
    /// Returns call-lock failures or the callback's error.
    pub fn try_serialize_call<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        let Some(token) = self
            .call_lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .try_acquire()?
        else {
            return Ok(None);
        };
        self.recover_calls();
        let result = action(self);
        self.call_lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .release(token)?;
        result.map(Some)
    }
    fn recover_calls(&mut self) {
        let recovered = self
            .call_lock
            .as_ref()
            .map_or(0, crate::shared_lock::SharedLock::recoveries);
        if recovered != self.call_recoveries {
            // SAFETY: The call lock is owned, all ledger slots are initialized and disjoint from queue state.
            unsafe {
                for index in 0..crate::modes::BUFFER_COUNT {
                    (*self.ledgers.add(index)).invalidate();
                }
            }
            self.call_recoveries = recovered;
        }
    }

    /// Keep producers stopped across a resize barrier, after their current bounded calls finish.
    /// # Errors
    /// Returns role or event failures.
    pub fn pause_producers(&self, paused: bool) -> Result<(), Error> {
        if !self.listener {
            return Err(Error::WrongRole);
        }
        // SAFETY: Pause state is atomic and the listener owns the manual-reset event.
        unsafe {
            (*self.paused).store(u32::from(paused), Ordering::Release);
            let result = if paused {
                ResetEvent(self.run_event)
            } else {
                SetEvent(self.run_event)
            };
            if result == 0 {
                return Err(os_error());
            }
        }
        Ok(())
    }
    /// Hold the call lock across a listener drain and native resize transaction.
    /// # Safety
    /// Keep this endpoint alive and release the returned token exactly once with
    /// `release_held_call`. Do not recursively acquire the call lock while held.
    /// # Errors
    /// Returns ownership failures; None means an in-flight producer must first drain.
    pub unsafe fn try_hold_call(&mut self) -> Result<Option<u64>, Error> {
        let token = self
            .call_lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .try_acquire()?;
        if token.is_some() {
            self.recover_calls();
        }
        Ok(token)
    }
    /// Release a manually held listener call transaction.
    /// # Safety
    /// Token must be the unique, unreleased result of this endpoint's `try_hold_call`.
    /// # Errors
    /// Returns ownership or event failures.
    pub unsafe fn release_held_call(&self, token: u64) -> Result<(), Error> {
        self.call_lock
            .as_ref()
            .ok_or(Error::Protocol(ProtocolError::Corrupt))?
            .release(token)
    }
    /// Borrow the ledger within a manually held listener transaction.
    /// # Safety
    /// Caller holds this endpoint's call token exclusively for the callback duration.
    /// # Errors
    /// Returns an invalid buffer or callback failure.
    pub unsafe fn held_legacy<T>(
        &mut self,
        buffer: u64,
        action: impl FnOnce(&mut crate::legacy::Ledger) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let ledger = self.ledger(buffer)?;
        // SAFETY: Caller guarantees exclusive call ownership; the initialized ledger is disjoint from queue/atomics.
        unsafe { action(&mut *ledger) }
    }
    /// Serialize native output and its bounded layout ledger as one session operation.
    /// # Errors
    /// Returns an invalid buffer, call-lock failure, or callback error.
    pub fn legacy_call<T>(
        &mut self,
        buffer: u64,
        action: impl FnOnce(&mut Self, &mut crate::legacy::Ledger) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.serialize_call(|endpoint| {
            let ledger = endpoint.ledger(buffer)?;
            // SAFETY: The call lock exclusively protects initialized ledger slots. The callback cannot let a borrow escape.
            unsafe { action(endpoint, &mut *ledger) }
        })
    }
    /// Serialize a native control; integrated credit listeners first acquire pending output.
    /// # Errors
    /// Returns native acquisition, lock or callback errors.
    pub fn control_call<T>(
        &mut self,
        buffer: u64,
        action: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if self.legacy_credit() {
            self.native_control(buffer, action)
        } else {
            self.serialize_call(action)
        }
    }
    /// Flush pending row credit before a native mutation, then invalidate cursor/layout prediction.
    /// # Errors
    /// Returns acquisition, call-lock or callback failures.
    pub fn native_control<T>(
        &mut self,
        buffer: u64,
        action: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let token = self.enter_native_control(buffer)?;
        let result = action(self);
        self.leave_call(token)?;
        result
    }
    #[inline(never)]
    fn enter_native_control(&mut self, buffer: u64) -> Result<u64, Error> {
        for _ in 0..64 {
            let token = self.enter_call()?;
            let ledger = match self.ledger(buffer) {
                Ok(ledger) => ledger,
                Err(error) => {
                    self.leave_call(token)?;
                    return Err(error);
                }
            };
            // SAFETY: enter_call owns the token protecting this mapped ledger.
            if unsafe { (*ledger).pending() } {
                let requested = self.request_legacy(buffer);
                self.leave_call(token)?;
                requested?;
                continue;
            }
            // SAFETY: Ownership transfers to the caller until leave_call(token).
            unsafe {
                (*ledger).invalidate();
            }
            return Ok(token);
        }
        Err(Error::Timeout)
    }
    /// Nonblocking listener acquisition; a producer never waits for the listener while owning this lock.
    /// # Errors
    /// Returns an invalid buffer, call-lock failure, or callback error.
    pub fn try_legacy_call<T>(
        &mut self,
        buffer: u64,
        action: impl FnOnce(&mut Self, &mut crate::legacy::Ledger) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        self.try_serialize_call(|endpoint| {
            let ledger = endpoint.ledger(buffer)?;
            // SAFETY: A successful try acquired the same exclusive call lock as every producer.
            unsafe { action(endpoint, &mut *ledger) }
        })
    }
    fn ledger(&self, buffer: u64) -> Result<*mut crate::legacy::Ledger, Error> {
        let index = usize::try_from(buffer.checked_sub(1).ok_or(Error::OperatingSystem(87))?)
            .map_err(|_| Error::OperatingSystem(87))?;
        if index >= crate::modes::BUFFER_COUNT {
            return Err(Error::OperatingSystem(87));
        }
        // SAFETY: The mapping owns BUFFER_COUNT initialized ledger slots.
        Ok(unsafe { self.ledgers.add(index) })
    }
    /// Request a native acquisition after releasing the call lock and blocking further native writes in the ledger.
    /// # Errors
    /// Returns an explicit backend failure or the bounded request timeout.
    pub fn acquire_legacy(&mut self, buffer: u64) -> Result<(), Error> {
        let index = usize::try_from(buffer.checked_sub(1).ok_or(Error::OperatingSystem(87))?)
            .map_err(|_| Error::OperatingSystem(87))?;
        if index >= crate::modes::BUFFER_COUNT {
            return Err(Error::OperatingSystem(87));
        }
        // SAFETY: Epoch slots and acquisition flags are initialized mapped atomics.
        let epoch = unsafe { (*self.epochs.add(index)).load(Ordering::Acquire) };
        self.send(Self::barrier(crate::protocol::Kind::LegacyAcquire, buffer))?;
        // SAFETY: The monotonic system clock is available on Windows 7.
        let started = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
        for _ in 0..257 {
            // SAFETY: Epoch and failure publication precede the manual-reset event signal.
            unsafe {
                let error = (*self.acquisition_error).load(Ordering::Acquire);
                if error != 0 {
                    return Err(Error::OperatingSystem(error));
                }
                if (*self.epochs.add(index)).load(Ordering::Acquire) != epoch
                    || (*self.acquisition).load(Ordering::Acquire) == 0
                {
                    return Ok(());
                }
            }
            let elapsed =
                unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
                    .saturating_sub(started);
            if elapsed >= 1000 {
                return Err(Error::Timeout);
            }
            self.wait(
                self.acquisition_event,
                u32::try_from(1000 - elapsed).unwrap_or(1),
            )?;
        }
        Err(Error::Timeout)
    }
    /// Block new producer calls before a credit acquisition. Existing calls finish their bounded prefix.
    /// # Errors
    /// Returns an invalid buffer or event error.
    pub fn request_legacy(&self, buffer: u64) -> Result<(), Error> {
        let buffer = u32::try_from(buffer).map_err(|_| Error::OperatingSystem(87))?;
        if buffer == 0 || buffer > u32::try_from(crate::modes::BUFFER_COUNT).unwrap_or(0) {
            return Err(Error::OperatingSystem(87));
        }
        // SAFETY: The flag is a mapped atomic; only its first requester resets the shared wake.
        unsafe {
            if (*self.acquisition)
                .compare_exchange(0, buffer, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
                && ResetEvent(self.acquisition_event) == 0
            {
                return Err(os_error());
            }
        }
        Ok(())
    }
    #[must_use]
    pub fn legacy_pending(&self) -> bool {
        self.legacy_pending_buffer().is_some()
    }
    /// The buffer whose acquisition producers are waiting for.
    #[must_use]
    pub fn legacy_pending_buffer(&self) -> Option<u64> {
        // SAFETY: Acquisition state is a mapped atomic independent of ledger ownership.
        let buffer = unsafe { (*self.acquisition).load(Ordering::Acquire) };
        (buffer != 0).then_some(u64::from(buffer))
    }
    /// Finish an acquisition while the listener owns the call lock. All waiting producers wake together.
    /// # Errors
    /// Returns an invalid buffer or event error. A failed acquisition fails subsequent native calls explicitly.
    pub fn complete_legacy(&self, buffer: u64, error: u32) -> Result<(), Error> {
        let index = usize::try_from(buffer.checked_sub(1).ok_or(Error::OperatingSystem(87))?)
            .map_err(|_| Error::OperatingSystem(87))?;
        if index >= crate::modes::BUFFER_COUNT {
            return Err(Error::OperatingSystem(87));
        }
        // SAFETY: Exclusive acquisition has completed; atomic publication makes its snapshot visible before wake.
        unsafe {
            if error == 0 {
                (*self.epochs.add(index)).fetch_add(1, Ordering::Release);
                let _ = (*self.acquisition).compare_exchange(
                    u32::try_from(buffer).unwrap_or(0),
                    0,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            } else {
                (*self.acquisition_error).store(error, Ordering::Release);
            }
            if SetEvent(self.acquisition_event) == 0 {
                return Err(os_error());
            }
        }
        Ok(())
    }

    /// Send one complete chunk, blocking on capacity rather than yielding or spinning.
    /// # Errors
    /// Returns protocol/OS errors or listener death; callers must not acknowledge unsent VT.
    pub fn send(&mut self, record: Record) -> Result<u64, Error> {
        // SAFETY: The endpoint owns a synchronization handle for the listener process.
        match unsafe {
            windows_sys::Win32::System::Threading::WaitForSingleObject(self.listener_process, 0)
        } {
            WAIT_TIMEOUT => self.publish(&record),
            WAIT_OBJECT_0 => Err(Error::ListenerGone),
            _ => Err(os_error()),
        }
    }
    /// Publish a legacy activity hint. Listener death is observed on blocking paths;
    /// unconsumed hints after death are harmless because the scraper remains authoritative.
    /// # Errors
    /// Returns transport failures. VT must use `send`, which checks listener liveness per chunk.
    pub fn notify(&mut self, record: Record) -> Result<u64, Error> {
        if record.kind != crate::protocol::Kind::LineFeeds as u32
            && record.kind != crate::protocol::Kind::Dirty as u32
        {
            return Err(Error::Protocol(ProtocolError::Corrupt));
        }
        self.publish(&record)
    }
    /// Publish a compact activity header, with the same ordering/recovery as full records.
    /// # Errors
    /// Returns transport failures or an invalid payload-bearing notice kind.
    pub fn notify_notice(&mut self, notice: Notice) -> Result<u64, Error> {
        // SAFETY: Shared counters are atomic and bounded; unsupported buffers use the queue.
        if notice.kind == crate::protocol::Kind::LineFeeds
            && unsafe { (*self.modes).legacy_notify(notice.buffer, notice.line_feeds) }
        {
            // SAFETY: The listener arms before waiting and rechecks both queue and counters.
            if unsafe { (*self.modes).wake(true, false) } && unsafe { SetEvent(self.data) } == 0 {
                return Err(os_error());
            }
            return Ok(0);
        }
        self.publish_with(|queue| queue.push_coalesced_notice(notice))
    }
    fn publish(&mut self, record: &Record) -> Result<u64, Error> {
        self.publish_until(None, record.requires_reply(), |queue| queue.push(*record))
    }
    fn publish_with(
        &mut self,
        push: impl FnMut(&mut SharedQueue) -> Result<u64, ProtocolError>,
    ) -> Result<u64, Error> {
        self.publish_until(None, false, push)
    }
    fn publish_until(
        &mut self,
        deadline: Option<u64>,
        urgent: bool,
        mut push: impl FnMut(&mut SharedQueue) -> Result<u64, ProtocolError>,
    ) -> Result<u64, Error> {
        let capacity = self.capacity;
        let data = self.data;
        let modes = self.modes;
        loop {
            let result = self.with_queue(|queue| {
                // Signal before publication under the mutex: writer death cannot lose a wake.
                // SAFETY: data is a live event owned by this endpoint.
                let pressure = queue.len().map_err(Error::Protocol)? == (SLOT_COUNT / 2) as u64;
                // SAFETY: Registry fields are disjoint atomics for the mapped lifetime.
                if (urgent || unsafe { (*modes).wake(queue.is_empty(), pressure) })
                    && unsafe { SetEvent(data) } == 0
                {
                    return Err(os_error());
                }
                let result = push(queue).map_err(Error::Protocol);
                if result == Err(Error::Protocol(ProtocolError::Full)) {
                    // SAFETY: Reset under the same mutex used by the consumer avoids lost wakes.
                    if unsafe { ResetEvent(capacity) } == 0 {
                        return Err(os_error());
                    }
                }
                result
            });
            match result {
                Ok(sequence) => return Ok(sequence),
                Err(Error::Protocol(ProtocolError::Full)) => {
                    let timeout = if let Some(deadline) = deadline {
                        // SAFETY: Monotonic clock needs no arguments.
                        let now = unsafe {
                            windows_sys::Win32::System::SystemInformation::GetTickCount64()
                        };
                        if now >= deadline {
                            return Err(Error::Timeout);
                        }
                        u32::try_from(deadline - now).unwrap_or(INFINITE - 1)
                    } else {
                        INFINITE
                    };
                    self.wait(self.capacity, timeout)?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// Whether a producer holds the call lock while it waits for this listener to
    /// answer a round trip still in the queue (`Queue::awaiting_reply`).
    /// # Errors
    /// Returns the wrong role, or queue ownership and corruption failures.
    pub fn awaiting_reply(&mut self) -> Result<bool, Error> {
        if !self.listener {
            return Err(Error::WrongRole);
        }
        self.with_queue(|queue| queue.awaiting_reply().map_err(Error::Protocol))
    }

    /// Drain one notice. A single agent owns consumption and coalesces reconciliation.
    /// # Errors
    /// Returns corruption/OS errors. Timeout is normal when a polling deadline expires.
    pub fn receive(&mut self, timeout_ms: u32) -> Result<Option<Record>, Error> {
        if !self.listener {
            return Err(Error::WrongRole);
        }
        let capacity = self.capacity;
        let result = self.with_queue(|queue| {
            // SAFETY: Signal under the mutex before freeing capacity; no abandoned-owner wake gap.
            if queue.is_full() && unsafe { SetEvent(capacity) } == 0 {
                return Err(os_error());
            }
            queue.pop().map_err(Error::Protocol)
        })?;
        if result.is_some() {
            return Ok(result);
        }
        self.wait(self.data, timeout_ms)?;
        let capacity = self.capacity;
        let result = self.with_queue(|queue| {
            // SAFETY: Signal under the mutex before freeing capacity; no abandoned-owner wake gap.
            if queue.is_full() && unsafe { SetEvent(capacity) } == 0 {
                return Err(os_error());
            }
            queue.pop().map_err(Error::Protocol)
        })?;
        Ok(result)
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if self.listener && !self.queue.is_null() {
            let _ = self.with_queue(|queue| {
                queue.close();
                Ok(())
            });
            // SAFETY: Wake blocked producers so they can observe close even before process death.
            unsafe {
                SetEvent(self.capacity);
            }
        }
        self.lock = None;
        self.call_lock = None;
        // SAFETY: Each nonnull resource is owned by this endpoint; no mapping references escape.
        unsafe {
            if !self.queue.is_null() {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.queue.cast(),
                });
            }
            for handle in [
                self.mapping,
                self.mutex,
                self.data,
                self.query,
                self.acquisition_event,
                self.run_event,
                self.capacity,
                self.listener_process,
            ] {
                if !handle.is_null() {
                    CloseHandle(handle);
                }
            }
        }
    }
}

fn validate_names(names: &Names<'_>) -> Result<(), Error> {
    let all = [names.mapping, names.mutex, names.data, names.capacity];
    for (index, name) in all.iter().enumerate() {
        if name.len() < 2 || name.len() > 240 || name.last() != Some(&0) {
            return Err(Error::InvalidName);
        }
        let body = name.get(..name.len() - 1).ok_or(Error::InvalidName)?;
        if body.contains(&0) {
            return Err(Error::InvalidName);
        }
        if all.iter().skip(index + 1).any(|other| name == other) {
            return Err(Error::InvalidName);
        }
    }
    Ok(())
}

fn os_error() -> Error {
    // SAFETY: LastError is thread-local and always readable.
    Error::OperatingSystem(unsafe { GetLastError() })
}
fn check_handle(handle: HANDLE) -> Result<(), Error> {
    if handle.is_null() {
        Err(os_error())
    } else {
        Ok(())
    }
}
fn check_created(handle: HANDLE) -> Result<(), Error> {
    check_handle(handle)?;
    // SAFETY: Called immediately after a creation API that documents this LastError value.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Err(Error::NameCollision);
    }
    Ok(())
}

fn call_name(names: &Names<'_>) -> Result<[u16; 256], Error> {
    derived_name(names, "-call")
}
fn derived_name(names: &Names<'_>, suffix: &str) -> Result<[u16; 256], Error> {
    let mut name = [0; 256];
    let body = names
        .mapping
        .get(..names.mapping.len().saturating_sub(1))
        .ok_or(Error::InvalidName)?;
    name.get_mut(..body.len())
        .ok_or(Error::InvalidName)?
        .copy_from_slice(body);
    for (target, source) in name.iter_mut().skip(body.len()).zip(suffix.encode_utf16()) {
        *target = source;
    }
    Ok(name)
}
