//! The standalone overlay (see `hook_overlay`) is extracted only into a newly secured
//! user cache directory.
use crate::windows::Handle;
use alloc::{format, string::String, vec::Vec};
use core::{fmt::Write, ptr};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, INVALID_HANDLE_VALUE},
    Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCryptCloseAlgorithmProvider, BCryptCreateHash,
        BCryptDestroyHash, BCryptFinishHash, BCryptHashData, BCryptOpenAlgorithmProvider,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        GetFileInformationByHandle, OPEN_EXISTING,
    },
    UI::Shell::SHGetFolderPathW,
};
use windows_sys::core::w;
pub(super) struct Image {
    pub(super) path: Vec<u16>,
    _directory: Handle,
    _file: Handle,
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
/// Keep file and directory rename/write locks through injection.
pub(super) fn image(exe: &str) -> Result<Image, u32> {
    let bytes = v7_platform_windows::read_file(exe)?;
    let Some(overlay) = crate::hook_overlay::find(&bytes)? else {
        return sidecar(exe);
    };
    // Verify the inflated DLL before its hash names (or reuses) a cache directory.
    let payload = crate::hook_overlay::inflate(&overlay)?;
    let hash = sha256(&payload)?;
    if hash != overlay.hash {
        return Err(23);
    }
    drop(bytes);
    cache(&payload, hash, "Voyager7Hook", "v7-hook.dll")
}
/// Copy `payload` (whose SHA-256 is `hash`) to
/// `%LOCALAPPDATA%\<prefix>-<hash>\<file>`, in a directory only this user can
/// open, unless that directory exists already; then verify the copy and keep
/// it and its directory open so neither can be replaced while in use.
pub(super) fn cache(
    payload: &[u8],
    hash: [u8; 32],
    prefix: &str,
    file: &str,
) -> Result<Image, u32> {
    let mut local = [0_u16; 260];
    // SAFETY: SHGetFolderPathW writes at most MAX_PATH units to this caller-owned buffer.
    if unsafe { SHGetFolderPathW(ptr::null_mut(), 28, ptr::null_mut(), 0, local.as_mut_ptr()) } < 0
    {
        return Err(3);
    }
    let count = local.iter().position(|&c| c == 0).ok_or(87_u32)?;
    let local = String::from_utf16(local.get(..count).ok_or(87_u32)?).map_err(|_| 87_u32)?;
    let mut digest = String::with_capacity(64);
    for byte in hash {
        write!(digest, "{byte:02x}").map_err(|_| 8_u32)?;
    }
    let directory = format!("{local}\\{prefix}-{digest}");
    let security = v7_hook::security::UserSecurity::current()?;
    let directory_wide = wide(&directory);
    // SAFETY: New cache directories get a protected DACL permitting only this user.
    let created = unsafe { CreateDirectoryW(directory_wide.as_ptr(), &security.attributes()) } != 0;
    if !created && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return Err(unsafe { GetLastError() });
    }
    let directory_handle = open(&directory_wide, FILE_FLAG_BACKUP_SEMANTICS)?;
    let file = format!("{directory}\\{file}");
    // Never write in an existing directory: its ACL and contents may belong to someone else.
    if created {
        v7_platform_windows::write_file(&file, payload)?;
    }
    let path = wide(&file);
    let file_handle = open(&path, 0)?;
    if sha256(&v7_platform_windows::read_file(&file)?)? != hash {
        return Err(23);
    }
    Ok(Image {
        path,
        _directory: directory_handle,
        _file: file_handle,
    })
}
fn sidecar(exe: &str) -> Result<Image, u32> {
    let (directory, _) = exe.rsplit_once('\\').ok_or(87_u32)?;
    let path = wide(&format!("{directory}\\v7-hook.dll"));
    Ok(Image {
        _directory: open(&wide(directory), FILE_FLAG_BACKUP_SEMANTICS)?,
        _file: open(&path, 0)?,
        path,
    })
}
fn open(path: &[u16], flags: u32) -> Result<Handle, u32> {
    // SAFETY: Paths are terminated; read sharing prevents replacement or modification while injected.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            0x8000_0000,
            FILE_SHARE_READ,
            ptr::null(),
            OPEN_EXISTING,
            flags | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(unsafe { GetLastError() });
    }
    let handle = Handle(handle);
    // SAFETY: The opened object is pinned against replacement; inspect the object,
    // never follow a cache junction/symlink to another injection path.
    let mut information: BY_HANDLE_FILE_INFORMATION = unsafe { core::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.0, &raw mut information) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(5);
    }
    Ok(handle)
}
pub(super) fn sha256(bytes: &[u8]) -> Result<[u8; 32], u32> {
    let mut algorithm: BCRYPT_ALG_HANDLE = ptr::null_mut();
    let mut hash: BCRYPT_HASH_HANDLE = ptr::null_mut();
    let mut digest = [0; 32];
    // SAFETY: Documented CNG interfaces; Windows 7 supports provider-allocated hash storage.
    unsafe {
        if BCryptOpenAlgorithmProvider(&raw mut algorithm, w!("SHA256"), ptr::null(), 0) < 0 {
            return Err(23);
        }
        let created = BCryptCreateHash(
            algorithm,
            &raw mut hash,
            ptr::null_mut(),
            0,
            ptr::null(),
            0,
            0,
        );
        let result = if created < 0 {
            created
        } else {
            let status = BCryptHashData(
                hash,
                bytes.as_ptr(),
                u32::try_from(bytes.len()).map_err(|_| 87_u32)?,
                0,
            );
            if status < 0 {
                status
            } else {
                BCryptFinishHash(hash, digest.as_mut_ptr(), 32, 0)
            }
        };
        if !hash.is_null() {
            BCryptDestroyHash(hash);
        }
        BCryptCloseAlgorithmProvider(algorithm, 0);
        if result < 0 {
            return Err(23);
        }
    }
    Ok(digest)
}
