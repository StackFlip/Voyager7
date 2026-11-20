//! Fast shared ownership with Windows mutex abandonment as its liveness oracle.
//! Each thread owns a unique named lifetime mutex, acquired once at registration.
//! Queue ownership is a CAS on that immutable token. No PID/TID reuse assumptions.
use crate::{protocol::Error as ProtocolError, security::UserSecurity, transport::Error};
use core::{
    cell::UnsafeCell,
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicU64, Ordering, fence},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_ABANDONED_0, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    },
    System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, MUTEX_MODIFY_STATE, OpenEventW, OpenMutexW,
        PROCESS_SYNCHRONIZE, ReleaseMutex, SetEvent, TlsAlloc, TlsFree, TlsGetValue, TlsSetValue,
        WaitForMultipleObjects, WaitForSingleObject,
    },
};

const ANCHORS: usize = 256;
#[derive(Debug)]
#[repr(C)]
pub(crate) struct Metadata {
    owner: AtomicU64,
    next: AtomicU64,
    waiters: AtomicU64,
    recovered: AtomicU64,
}
impl Metadata {
    pub const fn new() -> Self {
        Self {
            owner: AtomicU64::new(0),
            next: AtomicU64::new(1),
            waiters: AtomicU64::new(0),
            recovered: AtomicU64::new(0),
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Anchor {
    handle: HANDLE,
}
#[derive(Debug)]
pub(crate) struct SharedLock {
    #[cfg(feature = "profiling")]
    contentions: core::sync::atomic::AtomicU64,
    metadata: *const Metadata,
    listener: HANDLE,
    wake: HANDLE,
    registration: HANDLE,
    tls: u32,
    prefix: [u16; 128],
    prefix_length: usize,
    security: UserSecurity,
    anchors: UnsafeCell<[Anchor; ANCHORS]>,
}
impl SharedLock {
    pub fn new(
        metadata: *const Metadata,
        listener: HANDLE,
        prefix: &[u16],
        create: bool,
    ) -> Result<Self, Error> {
        let length = prefix
            .iter()
            .position(|unit| *unit == 0)
            .ok_or(Error::InvalidName)?;
        if length > 100 {
            return Err(Error::InvalidName);
        }
        // Every owner wait puts the listener in a WaitForMultipleObjects set.
        if !crate::wait_set::joins_wait_set(listener as isize) {
            return Err(Error::OperatingSystem(6));
        }
        let security = UserSecurity::current().map_err(Error::OperatingSystem)?;
        let mut result = Self {
            #[cfg(feature = "profiling")]
            contentions: core::sync::atomic::AtomicU64::new(0),
            metadata,
            listener,
            wake: null_mut(),
            registration: null_mut(),
            tls: u32::MAX,
            prefix: [0; 128],
            prefix_length: length,
            security,
            anchors: UnsafeCell::new([Anchor { handle: null_mut() }; ANCHORS]),
        };
        result
            .prefix
            .get_mut(..length)
            .ok_or(Error::InvalidName)?
            .copy_from_slice(prefix.get(..length).ok_or(Error::InvalidName)?);
        let name = result.name(None)?;
        // SAFETY: Names are terminated, security is user-only, and handles are owned by result.
        unsafe {
            result.registration = CreateMutexW(core::ptr::null(), 0, core::ptr::null());
            if result.registration.is_null() {
                return Err(os_error());
            }
            result.wake = if create {
                CreateEventW(&result.security.attributes(), 0, 0, name.as_ptr())
            } else {
                OpenEventW(PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE, 0, name.as_ptr())
            };
            if result.wake.is_null() {
                return Err(os_error());
            }
            if create && GetLastError() == ERROR_ALREADY_EXISTS {
                return Err(Error::NameCollision);
            }
            result.tls = TlsAlloc();
            if result.tls == u32::MAX {
                return Err(os_error());
            }
        }
        Ok(result)
    }
    fn metadata(&self) -> &Metadata {
        // SAFETY: Endpoint owns this disjoint mapped atomic field until the lock is dropped.
        unsafe { &*self.metadata }
    }
    fn name(&self, token: Option<u64>) -> Result<[u16; 128], Error> {
        let mut name = self.prefix;
        let suffix = if token.is_some() { "-thread-" } else { "-wake" };
        for (destination, source) in name
            .iter_mut()
            .skip(self.prefix_length)
            .zip(suffix.encode_utf16())
        {
            *destination = source;
        }
        if let Some(token) = token {
            for index in 0..16 {
                let nibble = u8::try_from((token >> ((15 - index) * 4)) & 15)
                    .map_err(|_| Error::InvalidName)?;
                *name
                    .get_mut(self.prefix_length + suffix.len() + index)
                    .ok_or(Error::InvalidName)? = u16::from(if nibble < 10 {
                    b'0' + nibble
                } else {
                    b'a' + nibble - 10
                });
            }
        }
        Ok(name)
    }
    fn token(&self) -> Result<u64, Error> {
        // SAFETY: TLS stores an opaque integer token, never a dereferenced pointer.
        let token = unsafe { TlsGetValue(self.tls) } as usize;
        if token != 0 {
            return u64::try_from(token).map_err(|_| Error::Protocol(ProtocolError::Exhausted));
        }
        // Registration is cold, serialized, and abandoned ownership is safe: anchor slots contain raw handles only.
        let waited = unsafe { WaitForSingleObject(self.registration, 10000) };
        if !matches!(waited, WAIT_OBJECT_0 | WAIT_ABANDONED_0) {
            return Err(Error::Timeout);
        }
        fence(Ordering::Acquire);
        let result = self.register();
        fence(Ordering::Release);
        // SAFETY: The registration mutex was acquired above, including abandonment.
        unsafe {
            ReleaseMutex(self.registration);
        }
        result
    }
    fn register(&self) -> Result<u64, Error> {
        let mut token = None;
        for _ in 0..256 {
            let next = self.metadata().next.load(Ordering::Relaxed);
            if next == u64::MAX {
                return Err(Error::Protocol(ProtocolError::Exhausted));
            }
            if self
                .metadata()
                .next
                .compare_exchange(next, next + 1, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                token = Some(next);
                break;
            }
        }
        let token = token.ok_or(Error::Timeout)?;
        let slot = self.anchor_slot()?;
        let name = self.name(Some(token))?;
        // SAFETY: The current thread owns this private lifetime mutex until its death/registration retirement.
        unsafe {
            let handle = CreateMutexW(&self.security.attributes(), 1, name.as_ptr());
            if handle.is_null() {
                return Err(os_error());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return Err(Error::NameCollision);
            }
            (*self.anchors.get())
                .get_mut(slot)
                .ok_or(Error::Protocol(ProtocolError::Corrupt))?
                .handle = handle;
            let value =
                usize::try_from(token).map_err(|_| Error::Protocol(ProtocolError::Exhausted))?;
            if TlsSetValue(self.tls, value as *const c_void) == 0 {
                return Err(os_error());
            }
        }
        Ok(token)
    }
    fn anchor_slot(&self) -> Result<usize, Error> {
        // SAFETY: The registration mutex exclusively protects the bounded raw-handle table.
        unsafe {
            for (index, anchor) in (*self.anchors.get()).iter_mut().enumerate() {
                if anchor.handle.is_null() {
                    return Ok(index);
                }
                let waited = WaitForSingleObject(anchor.handle, 0);
                if matches!(waited, WAIT_OBJECT_0 | WAIT_ABANDONED_0) {
                    ReleaseMutex(anchor.handle);
                    let handle = core::mem::replace(&mut anchor.handle, null_mut());
                    CloseHandle(handle);
                    return Ok(index);
                }
            }
        }
        Err(Error::Protocol(ProtocolError::Exhausted))
    }
    pub fn acquire(&self) -> Result<u64, Error> {
        let token = self.token()?;
        for attempt in 0..256 {
            #[cfg(not(feature = "profiling"))]
            let _ = attempt;
            if self
                .metadata()
                .owner
                .compare_exchange(0, token, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                return Ok(token);
            }
            #[cfg(feature = "profiling")]
            if attempt == 0 {
                self.contentions.fetch_add(1, Ordering::Relaxed);
            }
            core::hint::spin_loop();
        }
        // At most one wait per registered token; stale dead waiters cannot exceed the non-wrapping token counter.
        self.metadata().waiters.fetch_add(1, Ordering::AcqRel);
        let result = self.acquire_slow(token);
        self.metadata().waiters.fetch_sub(1, Ordering::AcqRel);
        result
    }
    pub fn try_acquire(&self) -> Result<Option<u64>, Error> {
        let token = self.token()?;
        if self
            .metadata()
            .owner
            .compare_exchange(0, token, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            return Ok(Some(token));
        }
        let owner = self.metadata().owner.load(Ordering::Acquire);
        if owner != 0 && owner != token && self.wait_owner_ms(owner, 0)? {
            self.recover(owner);
        }
        Ok(self
            .metadata()
            .owner
            .compare_exchange(0, token, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
            .then_some(token))
    }
    fn acquire_slow(&self, token: u64) -> Result<u64, Error> {
        for _ in 0..1000 {
            if self
                .metadata()
                .owner
                .compare_exchange(0, token, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                return Ok(token);
            }
            let owner = self.metadata().owner.load(Ordering::Acquire);
            if owner == 0 {
                continue;
            }
            if owner == token {
                return Err(Error::Protocol(ProtocolError::Corrupt));
            }
            if self.wait_owner(owner)? {
                self.recover(owner);
            }
        }
        Err(Error::Timeout)
    }
    fn recover(&self, owner: u64) {
        if self
            .metadata()
            .owner
            .compare_exchange(owner, 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            // Each token can be abandoned only once; recoveries cannot exceed the non-wrapping token counter.
            self.metadata().recovered.fetch_add(1, Ordering::Relaxed);
            // SAFETY: Wake another contender; a timed wait also rechecks a free lock after a killed waiter.
            unsafe {
                SetEvent(self.wake);
            }
        }
    }
    fn wait_owner(&self, owner: u64) -> Result<bool, Error> {
        self.wait_owner_ms(owner, 10)
    }
    fn wait_owner_ms(&self, owner: u64, timeout: u32) -> Result<bool, Error> {
        let name = self.name(Some(owner))?;
        // SAFETY: A lifetime mutex is never released by its live registered thread. No PID/TID lookup is needed.
        unsafe {
            let life = OpenMutexW(PROCESS_SYNCHRONIZE | MUTEX_MODIFY_STATE, 0, name.as_ptr());
            if life.is_null() {
                if GetLastError() == 2 {
                    return Ok(true);
                }
                return Err(os_error());
            }
            let handles = [self.listener, self.wake, life];
            let waited = WaitForMultipleObjects(3, handles.as_ptr(), 0, timeout);
            let dead = waited == WAIT_OBJECT_0 + 2 || waited == WAIT_ABANDONED_0 + 2;
            if dead {
                ReleaseMutex(life);
            }
            CloseHandle(life);
            if waited == WAIT_OBJECT_0 {
                return Err(Error::ListenerGone);
            }
            if dead || waited == WAIT_OBJECT_0 + 1 || waited == WAIT_TIMEOUT {
                return Ok(dead);
            }
            Err(os_error())
        }
    }
    pub fn release(&self, token: u64) -> Result<(), Error> {
        if self
            .metadata()
            .owner
            .compare_exchange(token, 0, Ordering::Release, Ordering::Relaxed)
            .is_err()
        {
            return Err(Error::Protocol(ProtocolError::Corrupt));
        }
        if self.metadata().waiters.load(Ordering::Acquire) != 0 {
            // SAFETY: Contenders use an auto-reset wake plus periodic owner rechecks; publication preceded this wake.
            if unsafe { SetEvent(self.wake) } == 0 {
                return Err(os_error());
            }
        }
        Ok(())
    }
    pub fn contentions(&self) -> u64 {
        #[cfg(feature = "profiling")]
        {
            self.contentions.load(Ordering::Relaxed)
        }
        #[cfg(not(feature = "profiling"))]
        {
            let _ = self;
            0
        }
    }
    pub fn recoveries(&self) -> u64 {
        self.metadata().recovered.load(Ordering::Acquire)
    }
}
impl Drop for SharedLock {
    fn drop(&mut self) {
        // SAFETY: Endpoint lifetime rules exclude concurrent users. Retired tokens will never reacquire ownership.
        unsafe {
            if self.tls != u32::MAX {
                TlsFree(self.tls);
            }
            for anchor in &mut *self.anchors.get() {
                if !anchor.handle.is_null() {
                    CloseHandle(anchor.handle);
                }
            }
            if !self.wake.is_null() {
                CloseHandle(self.wake);
            }
            if !self.registration.is_null() {
                CloseHandle(self.registration);
            }
        }
    }
}
fn os_error() -> Error {
    Error::OperatingSystem(unsafe { GetLastError() })
}
