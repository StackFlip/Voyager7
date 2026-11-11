//! User-only security descriptors for named session objects.
use core::{
    ffi::c_void,
    mem::{size_of, transmute},
    ptr::null_mut,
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

impl UserSecurity {
    /// Read the current process token and construct its user-only DACL.
    /// Security API functions are dynamically resolved; the DLL import table stays kernel32-only.
    /// # Errors
    /// Returns a Windows error code if the token cannot be queried or validated.
    pub fn current() -> Result<Self, u32> {
        let library = crate::system_library::load("advapi32.dll")?;
        // SAFETY: Library remains loaded for the full duration of token querying.
        let result = unsafe { query_user(library) };
        // SAFETY: This function owns the loader reference and no function pointers escape.
        unsafe {
            FreeLibrary(library);
        }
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
