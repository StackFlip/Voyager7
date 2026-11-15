//! User-only security descriptors for named session objects.
use core::{
    cell::UnsafeCell,
    ffi::c_void,
    mem::{size_of, transmute},
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FreeLibrary, GetLastError, HANDLE},
    Security::SECURITY_ATTRIBUTES,
    System::{LibraryLoader::GetProcAddress, Threading::GetCurrentProcess},
};

/// A protected self-relative DACL containing exactly one allow ACE for the user.
#[derive(Debug)]
#[repr(C, align(8))]
pub struct UserSecurity {
    descriptor: [u8; 128],
}

/// Pointer-free copy of the descriptor carried in the initialization argument.
pub type Wire = [u64; 16];
struct Cache(UnsafeCell<[u8; 128]>);
// SAFETY: Written once while STATE is 1 and only read after STATE publishes 2.
unsafe impl Sync for Cache {}
static CACHE: Cache = Cache(UnsafeCell::new([0; 128]));
static STATE: AtomicU32 = AtomicU32::new(0);

impl UserSecurity {
    /// Read the current process token and construct its user-only DACL.
    /// Security API functions are dynamically resolved; the DLL import table stays kernel32-only.
    /// The process user never changes, so the first descriptor serves every later caller.
    /// # Errors
    /// Returns a Windows error code if the token cannot be queried or validated.
    pub fn current() -> Result<Self, u32> {
        if STATE.load(Ordering::Acquire) == 2 {
            // SAFETY: State 2 is published only after the single writer finished.
            return Ok(Self {
                descriptor: unsafe { *CACHE.0.get() },
            });
        }
        let result = Self::query()?;
        result.remember();
        Ok(result)
    }
    fn remember(&self) {
        if STATE
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            // SAFETY: The exchange above elected this thread as the only writer.
            unsafe {
                *CACHE.0.get() = self.descriptor;
            }
            STATE.store(2, Ordering::Release);
        }
    }
    /// Descriptor for a same-user child, which then needs no token query or advapi32 load.
    #[must_use]
    pub fn wire(&self) -> Wire {
        let mut wire = [0; 16];
        for (word, bytes) in wire.iter_mut().zip(self.descriptor.chunks_exact(8)) {
            *word = u64::from_le_bytes(bytes.try_into().unwrap_or([0; 8]));
        }
        wire
    }
    /// Accept the injecting parent's descriptor if it is exactly the layout `descriptor` writes.
    /// A child of another user cannot open the session mapping, so the users are the same.
    /// Returns false, leaving the token query in place, for anything else.
    #[must_use]
    pub fn adopt(wire: &Wire) -> bool {
        let mut bytes = [0; 128];
        for (chunk, word) in bytes.chunks_exact_mut(8).zip(wire) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        let count = usize::from(bytes.get(37).copied().unwrap_or(0));
        let sid = 8 + count * 4;
        let expected = descriptor(bytes.get(36..36 + sid).unwrap_or(&[]));
        if bytes.get(36) != Some(&1) || count == 0 || count > 15 {
            return false;
        }
        match expected {
            Ok(expected) if expected.descriptor == bytes => {
                expected.remember();
                true
            }
            _ => false,
        }
    }
    fn query() -> Result<Self, u32> {
        let started = crate::perf::ticks();
        let library = crate::system_library::load("advapi32.dll")?;
        // SAFETY: Library remains loaded for the full duration of token querying.
        let result = unsafe { query_user(library) };
        // SAFETY: This function owns the loader reference and no function pointers escape.
        unsafe {
            FreeLibrary(library);
        }
        crate::perf::security(crate::perf::ticks().saturating_sub(started));
        result
    }

    /// Borrow attributes for immediate kernel object creation. Handles never inherit.
    #[must_use]
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.descriptor.as_ptr().cast_mut().cast(),
            bInheritHandle: 0,
        }
    }
}

unsafe fn query_user(library: *mut c_void) -> Result<UserSecurity, u32> {
    type OpenToken = unsafe extern "system" fn(HANDLE, u32, *mut HANDLE) -> i32;
    type TokenInfo = unsafe extern "system" fn(HANDLE, i32, *mut c_void, u32, *mut u32) -> i32;
    // SAFETY: Exact ABI signatures of the documented exports, while library is loaded.
    let (open, info) = unsafe {
        let open = GetProcAddress(library, c"OpenProcessToken".as_ptr().cast()).ok_or(127u32)?;
        let info = GetProcAddress(library, c"GetTokenInformation".as_ptr().cast()).ok_or(127u32)?;
        (
            transmute::<unsafe extern "system" fn() -> isize, OpenToken>(open),
            transmute::<unsafe extern "system" fn() -> isize, TokenInfo>(info),
        )
    };
    let mut token = null_mut();
    // SAFETY: Output token pointer is writable; TOKEN_QUERY is the only requested access.
    if unsafe { open(GetCurrentProcess(), 8, &raw mut token) } == 0 {
        return Err(last_error());
    }
    let mut buffer = [0u64; 128];
    let mut returned = 0;
    // SAFETY: Buffer is aligned and 1024 bytes long; TokenUser information class is 1.
    let result = unsafe {
        info(
            token,
            1,
            buffer.as_mut_ptr().cast(),
            1024,
            &raw mut returned,
        )
    };
    let error = last_error();
    // SAFETY: token is the live owned handle returned above.
    unsafe {
        CloseHandle(token);
    }
    if result == 0 {
        return Err(error);
    }
    // SAFETY: The token buffer remains live while its SID pointer is validated and copied.
    unsafe { descriptor_from_token(&buffer, returned as usize) }
}

unsafe fn descriptor_from_token(buffer: &[u64; 128], returned: usize) -> Result<UserSecurity, u32> {
    let start = buffer.as_ptr() as usize;
    if returned < size_of::<usize>() || returned > 1024 {
        return Err(1337);
    }
    // SAFETY: TokenUser begins with SID_AND_ATTRIBUTES, whose first member is a SID pointer.
    let sid = unsafe { buffer.as_ptr().cast::<usize>().read() };
    if sid < start || sid > start + returned - 8 {
        return Err(1337);
    }
    // SAFETY: Eight SID header bytes lie in the returned initialized buffer.
    let header = unsafe { core::slice::from_raw_parts(sid as *const u8, 8) };
    let revision = header.first().copied().ok_or(1337u32)?;
    let count = header.get(1).copied().ok_or(1337u32)?;
    if revision != 1 || count > 15 {
        return Err(1337);
    }
    let length = 8 + usize::from(count) * 4;
    if sid + length > start + returned {
        return Err(1337);
    }
    // SAFETY: Full SID length was checked against the returned token buffer.
    let sid = unsafe { core::slice::from_raw_parts(sid as *const u8, length) };
    descriptor(sid)
}

fn descriptor(sid: &[u8]) -> Result<UserSecurity, u32> {
    let mut result = UserSecurity {
        descriptor: [0; 128],
    };
    let bytes = &mut result.descriptor;
    put(bytes, 0, &[1, 0, 4, 0x90])?; // Revision, PRESENT | PROTECTED | SELF_RELATIVE.
    put(bytes, 16, &20u32.to_le_bytes())?; // DACL offset.
    put(bytes, 20, &[2, 0])?; // ACL revision.
    let acl_bytes = u16::try_from(16 + sid.len()).map_err(|_| 1337u32)?;
    put(bytes, 22, &acl_bytes.to_le_bytes())?;
    put(bytes, 24, &1u16.to_le_bytes())?; // One ACE.
    let entry_size = u16::try_from(8 + sid.len()).map_err(|_| 1337u32)?;
    put(bytes, 30, &entry_size.to_le_bytes())?; // ACCESS_ALLOWED_ACE, no inheritance flags.
    put(bytes, 32, &0x1000_0000u32.to_le_bytes())?; // GENERIC_ALL.
    put(bytes, 36, sid)?;
    Ok(result)
}

fn put(destination: &mut [u8], offset: usize, source: &[u8]) -> Result<(), u32> {
    let target = destination
        .get_mut(offset..offset + source.len())
        .ok_or(1337u32)?;
    target.copy_from_slice(source);
    Ok(())
}

fn last_error() -> u32 {
    // SAFETY: Thread-local LastError is always readable.
    unsafe { GetLastError() }
}
