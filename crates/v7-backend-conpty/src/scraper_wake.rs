//! One-byte pipe lookahead wakes the console agent without an idle polling loop.
use crate::windows::Handle;
use alloc::boxed::Box;
use core::{
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, WAIT_OBJECT_0},
    Storage::FileSystem::ReadFile,
    System::Threading::{CreateEventW, CreateThread, INFINITE, SetEvent, WaitForSingleObject},
};
struct Shared {
    input: HANDLE,
    ready: Handle,
    consumed: Handle,
    kind: AtomicU32,
}
pub(super) struct Wake {
    shared: &'static Shared,
    thread: Handle,
}
impl Wake {
    pub(super) fn new(input: HANDLE) -> Result<Self, u32> {
        // SAFETY: Anonymous auto-reset events and process-lifetime boxed context for the input thread.
        unsafe {
            let mut wake = Self {
                shared: Box::leak(Box::new(Shared {
                    input,
                    ready: Handle(CreateEventW(ptr::null(), 0, 0, ptr::null())),
                    consumed: Handle(CreateEventW(ptr::null(), 0, 0, ptr::null())),
                    kind: AtomicU32::new(0),
                })),
                thread: Handle(ptr::null_mut()),
            };
            if wake.shared.ready.0.is_null() || wake.shared.consumed.0.is_null() {
                return Err(GetLastError());
            }
            wake.thread.0 = CreateThread(
                ptr::null(),
                0,
                Some(reader),
                ptr::from_ref(wake.shared).cast_mut().cast(),
                0,
                ptr::null_mut(),
            );
            if wake.thread.0.is_null() {
                return Err(GetLastError());
            }
            Ok(wake)
        }
    }
    pub(super) fn take(&self) -> Result<Option<u8>, u32> {
        let kind = self.shared.kind.load(Ordering::Acquire);
        if kind == 257 {
            return Err(109);
        }
        if kind == 0 {
            return Ok(None);
        }
        Ok(Some(u8::try_from(kind - 1).map_err(|_| 87_u32)?))
    }
    pub(super) fn consumed(&self) {
        self.shared.kind.store(0, Ordering::Release);
        // SAFETY: Event has process lifetime.
        unsafe {
            SetEvent(self.shared.consumed.0);
        }
    }
    pub(super) fn wait(&self, activity: Option<HANDLE>, milliseconds: u32) {
        // SAFETY: Event stays live until reader joins; timeout bounds this wait.
        unsafe {
            if let Some(activity) = activity {
                let handles = [self.shared.ready.0, activity];
                windows_sys::Win32::System::Threading::WaitForMultipleObjects(
                    2,
                    handles.as_ptr(),
                    0,
                    milliseconds,
                );
            } else {
                WaitForSingleObject(self.shared.ready.0, milliseconds);
            }
        }
    }
}
// The mailbox is allocated once per agent and intentionally has process lifetime.
// A blocked input read therefore never races freeing its context during ExitProcess.
unsafe extern "system" fn reader(context: *mut core::ffi::c_void) -> u32 {
    // SAFETY: The mailbox was leaked once at agent initialization and has process lifetime.
    let shared = unsafe { &*context.cast::<Shared>() };
    // Intentional lifetime loop; exactly one pipe byte is published per handshake.
    loop {
        assert!(shared.kind.load(Ordering::Acquire) <= 257);
        let mut kind = 0_u8;
        let mut count = 0;
        // SAFETY: One writable byte, live pipe and events owned by Wake.
        unsafe {
            if ReadFile(
                shared.input,
                &raw mut kind,
                1,
                &raw mut count,
                ptr::null_mut(),
            ) == 0
                || count != 1
            {
                shared.kind.store(257, Ordering::Release);
                SetEvent(shared.ready.0);
                return 0;
            }
            shared.kind.store(u32::from(kind) + 1, Ordering::Release);
            SetEvent(shared.ready.0);
            if WaitForSingleObject(shared.consumed.0, INFINITE) != WAIT_OBJECT_0 {
                return 1;
            }
        }
    }
}
