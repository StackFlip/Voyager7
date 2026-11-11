//! Windows shared queue. Kernel mutex abandonment provides producer recovery.
use crate::protocol::{Error as ProtocolError, Queue, Record, SLOT_COUNT};
use core::{
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{Ordering, fence},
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
    capacity: HANDLE,
    listener_process: HANDLE,
    queue: *mut SharedQueue,
    listener: bool,
}

impl Endpoint {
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
                u32::try_from(size_of::<SharedQueue>())
                    .map_err(|_| Error::Protocol(ProtocolError::Oversized))?,
                names.mapping.as_ptr(),
            );
            check_created(endpoint.mapping)?;
            endpoint.mutex = CreateMutexW(security, 1, names.mutex.as_ptr());
            check_created(endpoint.mutex)?;
            endpoint.data = CreateEventW(security, 0, 0, names.data.as_ptr());
            check_created(endpoint.data)?;
            endpoint.capacity = CreateEventW(security, 1, 1, names.capacity.as_ptr());
            check_created(endpoint.capacity)?;
            endpoint.listener_process = OpenProcess(PROCESS_SYNCHRONIZE, 0, listener_pid);
            check_handle(endpoint.listener_process)?;
            endpoint.map()?;
            // Mapping is new, zero-filled, correctly aligned, and privately locked.
            (*endpoint.queue).initialize();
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
        endpoint.with_queue(|queue| queue.validate().map_err(Error::Protocol))?;
        Ok(endpoint)
    }

    fn empty(listener: bool) -> Self {
        Self {
            mapping: null_mut(),
            mutex: null_mut(),
            data: null_mut(),
            capacity: null_mut(),
            listener_process: null_mut(),
            queue: null_mut(),
            listener,
        }
    }

    unsafe fn map(&mut self) -> Result<(), Error> {
        // SAFETY: Mapping handle is owned; explicit size prevents mapping a smaller foreign layout.
        self.queue = unsafe {
            MapViewOfFile(
                self.mapping,
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                size_of::<SharedQueue>(),
            )
        }
        .Value
        .cast();
        if self.queue.is_null() {
            return Err(os_error());
        }
        Ok(())
    }

    fn with_queue<T>(
        &mut self,
        action: impl FnOnce(&mut SharedQueue) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.wait(self.mutex, 10000)?;
        fence(Ordering::Acquire);
        // SAFETY: A mapped, initialized queue is exclusively protected by the session mutex.
        let result = action(unsafe { &mut *self.queue });
        fence(Ordering::Release);
        // SAFETY: wait returned only after acquiring the mutex, including abandonment.
        if unsafe { ReleaseMutex(self.mutex) } == 0 {
            return Err(os_error());
        }
        result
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

    /// Send one complete chunk, blocking on capacity rather than yielding or spinning.
    /// # Errors
    /// Returns protocol/OS errors or listener death; callers must not acknowledge unsent VT.
    pub fn send(&mut self, record: Record) -> Result<u64, Error> {
        let capacity = self.capacity;
        let data = self.data;
        loop {
            let result = self.with_queue(|queue| {
                // Signal before publication under the mutex: writer death cannot lose a wake.
                // SAFETY: data is a live event owned by this endpoint.
                if unsafe { SetEvent(data) } == 0 {
                    return Err(os_error());
                }
                let result = queue.push(record).map_err(Error::Protocol);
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
                Err(Error::Protocol(ProtocolError::Full)) => self.wait(self.capacity, INFINITE)?,
                Err(error) => return Err(error),
            }
        }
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
            if unsafe { SetEvent(capacity) } == 0 {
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
            if unsafe { SetEvent(capacity) } == 0 {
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
