//! Win7-compatible font enumeration and read-only mapping. All work is reconfiguration.
use alloc::{format, string::String, sync::Arc, vec, vec::Vec};
use core::ptr::{null, null_mut};
use v7_text::discovery::{FACE_CAP, Index, inspect};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FindClose,
        FindFirstFileW, FindNextFileW, GetFileAttributesExW, GetFileExInfoStandard, GetFileSizeEx,
        OPEN_EXISTING, WIN32_FILE_ATTRIBUTE_DATA, WIN32_FIND_DATAW,
    },
    System::{
        Environment::{ExpandEnvironmentStringsW, GetEnvironmentVariableW},
        LibraryLoader::GetModuleFileNameW,
        Memory::{
            CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            PAGE_READONLY, UnmapViewOfFile,
        },
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Registry::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RegCloseKey,
            RegEnumValueW, RegOpenKeyExW,
        },
    },
};
const FILE_CAP: usize = 4096;
const MAP_BYTES_CAP: i64 = 128 * 1024 * 1024;
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(core::iter::once(0)).collect()
}
fn string(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
}
#[must_use]
pub fn environment(name: &str) -> String {
    let mut buffer = vec![0_u16; 32768];
    // SAFETY: Name is terminated, buffer length matches writable storage.
    let count = unsafe { GetEnvironmentVariableW(wide(name).as_ptr(), buffer.as_mut_ptr(), 32768) };
    buffer
        .get(..count as usize)
        .map_or_else(String::new, string)
}
#[must_use]
pub fn ticks() -> i64 {
    let mut ticks = 0;
    // SAFETY: Output points to a live i64.
    unsafe {
        QueryPerformanceCounter(&raw mut ticks);
    }
    ticks
}
#[must_use]
pub fn elapsed_us(start: i64) -> i64 {
    let mut frequency = 0;
    // SAFETY: Output points to a live i64.
    unsafe {
        QueryPerformanceFrequency(&raw mut frequency);
    }
    (ticks() - start) * 1_000_000 / frequency.max(1)
}
pub struct Mapping {
    address: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
}
// SAFETY: The view is immutable and lives until the last Arc is dropped.
unsafe impl Send for Mapping {}
// SAFETY: Shared access is read-only; the mapping cannot be mutated through this API.
unsafe impl Sync for Mapping {}
impl AsRef<[u8]> for Mapping {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: Successful mapping covers len bytes; Drop runs after all borrows.
        unsafe { core::slice::from_raw_parts(self.address.Value.cast(), self.len) }
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: This object uniquely owns the mapped view.
        unsafe {
            UnmapViewOfFile(self.address);
        }
    }
}
/// # Errors
/// Returns an error for inaccessible, empty, or oversized fonts.
pub fn map(path: &str) -> Result<Arc<Mapping>, u32> {
    if path.contains('\0') {
        return Err(1);
    }
    // SAFETY: Terminated path, read-only open, optional arguments null.
    let file = unsafe {
        CreateFileW(
            wide(path).as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        return Err(1);
    }
    let mut size = 0;
    // SAFETY: File is live and output writable.
    let valid =
        unsafe { GetFileSizeEx(file, &raw mut size) } != 0 && size > 0 && size <= MAP_BYTES_CAP;
    // SAFETY: File is live. Mapping is read-only and unnamed.
    let mapping = if valid {
        unsafe { CreateFileMappingW(file, null(), PAGE_READONLY, 0, 0, null()) }
    } else {
        null_mut()
    };
    // SAFETY: Close the owned file; the section retains its own reference.
    unsafe {
        CloseHandle(file);
    }
    if mapping.is_null() {
        return Err(1);
    }
    // SAFETY: Live section, read-only view over its complete length.
    let address = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
    // SAFETY: The view retains the section independently.
    unsafe {
        CloseHandle(mapping);
    }
    if address.Value.is_null() {
        return Err(1);
    }
    Ok(Arc::new(Mapping {
        address,
        len: usize::try_from(size).map_err(|_| 1_u32)?,
    }))
}
#[derive(Debug)]
struct Catalog {
    files: Vec<(String, bool)>,
    signature: u64,
}
impl Catalog {
    fn hash(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.signature ^= u64::from(*byte);
            self.signature = self.signature.wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn add(&mut self, path: String, sidecar: bool) {
        self.hash(path.as_bytes());
        let mut metadata = WIN32_FILE_ATTRIBUTE_DATA::default();
        // SAFETY: Terminated path and output storage matching the requested info class.
        if unsafe {
            GetFileAttributesExW(
                wide(&path).as_ptr(),
                GetFileExInfoStandard,
                (&raw mut metadata).cast(),
            )
        } != 0
        {
            self.hash(&metadata.ftLastWriteTime.dwLowDateTime.to_le_bytes());
            self.hash(&metadata.ftLastWriteTime.dwHighDateTime.to_le_bytes());
            self.hash(&metadata.nFileSizeLow.to_le_bytes());
            self.hash(&metadata.nFileSizeHigh.to_le_bytes());
        }
        if self.files.len() < FILE_CAP
            && !self
                .files
                .iter()
                .any(|(p, _)| p.eq_ignore_ascii_case(&path))
        {
            self.files.push((path, sidecar));
        }
    }
    fn folder(&mut self, folder: &str, sidecar: bool) {
        self.hash(folder.as_bytes());
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: Search name terminated, output writable.
        let handle =
            unsafe { FindFirstFileW(wide(&format!("{folder}\\*")).as_ptr(), &raw mut data) };
        if handle == INVALID_HANDLE_VALUE {
            return;
        }
        for _ in 0..FILE_CAP {
            let name = string(&data.cFileName);
            let lower = name.to_ascii_lowercase();
            if [".ttf", ".ttc", ".otf", ".otc"]
                .iter()
                .any(|ext| lower.ends_with(ext))
            {
                self.hash(&data.ftLastWriteTime.dwLowDateTime.to_le_bytes());
                self.hash(&data.ftLastWriteTime.dwHighDateTime.to_le_bytes());
                self.hash(&data.nFileSizeLow.to_le_bytes());
                self.hash(&data.nFileSizeHigh.to_le_bytes());
                self.add(format!("{folder}\\{name}"), sidecar);
            }
            // SAFETY: Search handle is live and output writable.
            if unsafe { FindNextFileW(handle, &raw mut data) } == 0 {
                break;
            }
        }
        // SAFETY: Owns this enumeration handle.
        unsafe {
            FindClose(handle);
        }
    }
    fn registry(&mut self, root: windows_sys::Win32::System::Registry::HKEY, folder: &str) {
        let mut key = null_mut();
        // SAFETY: Key name terminated and output writable.
        if unsafe {
            RegOpenKeyExW(
                root,
                wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts").as_ptr(),
                0,
                KEY_READ,
                &raw mut key,
            )
        } != 0
        {
            return;
        }
        for i in 0..4096 {
            let mut name = [0_u16; 1024];
            let mut value = vec![0_u16; 32768];
            let (mut name_len, mut size, mut kind) = (1024, 65536, 0);
            // SAFETY: Buffers cover the supplied character/byte sizes.
            let status = unsafe {
                RegEnumValueW(
                    key,
                    i,
                    name.as_mut_ptr(),
                    &raw mut name_len,
                    null(),
                    &raw mut kind,
                    value.as_mut_ptr().cast(),
                    &raw mut size,
                )
            };
            if status == 259 {
                break;
            }
            if status != 0 || ![REG_SZ, REG_EXPAND_SZ].contains(&kind) {
                continue;
            }
            let mut path = string(&value);
            if kind == REG_EXPAND_SZ {
                let mut expanded = vec![0_u16; 32768];
                // SAFETY: Input terminated, output covers the declared character count.
                let count = unsafe {
                    ExpandEnvironmentStringsW(wide(&path).as_ptr(), expanded.as_mut_ptr(), 32768)
                };
                if count == 0 || count > 32768 {
                    continue;
                }
                path = string(&expanded);
            }
            self.hash(string(&name).as_bytes());
            self.add(
                if path.contains(':') || path.starts_with(r"\\") {
                    path
                } else {
                    format!("{folder}\\{path}")
                },
                false,
            );
        }
        // SAFETY: Owns the opened key.
        unsafe {
            RegCloseKey(key);
        }
    }
}
#[derive(Debug)]
pub struct Discovery {
    pub index: Index,
    pub cached: bool,
    pub time_us: i64,
    pub cache_bytes: usize,
}
/// # Errors
/// Returns an error only if the bounded index cannot be built.
pub fn discover() -> Result<Discovery, u32> {
    let start = ticks();
    let system = format!("{}\\Fonts", environment("WINDIR"));
    let local = environment("LOCALAPPDATA");
    let mut module = vec![0_u16; 32768];
    // SAFETY: Null module means current executable, output buffer is writable.
    unsafe {
        GetModuleFileNameW(null_mut(), module.as_mut_ptr(), 32768);
    }
    let exe = string(&module);
    let directory = exe.rsplit_once('\\').map_or(".", |(dir, _)| dir);
    let mut catalog = Catalog {
        files: Vec::new(),
        signature: 0xcbf2_9ce4_8422_2325,
    };
    catalog.folder(&system, false);
    catalog.folder(&format!("{local}\\Microsoft\\Windows\\Fonts"), false);
    catalog.folder(&format!("{directory}\\fonts"), true);
    catalog.registry(HKEY_LOCAL_MACHINE, &system);
    catalog.registry(HKEY_CURRENT_USER, &system);
    let cache_directory = format!("{local}\\Voyager7");
    let cache = format!("{cache_directory}\\fonts-v3.cache");
    if let Ok(bytes) = crate::read_file(&cache)
        && let Some(index) = Index::parse(&bytes, catalog.signature)
    {
        return Ok(Discovery {
            index,
            cached: true,
            time_us: elapsed_us(start),
            cache_bytes: bytes.len(),
        });
    }
    let mut index = Index {
        signature: catalog.signature,
        faces: Vec::new(),
    };
    for (path, sidecar) in catalog.files {
        if let Ok(data) = map(&path) {
            for face in inspect(data.as_ref().as_ref(), &path, sidecar) {
                if index.faces.len() < FACE_CAP {
                    index.faces.push(face);
                }
            }
        }
    }
    let bytes = index.serialize();
    // SAFETY: Directory path is terminated; security attributes optional.
    unsafe {
        CreateDirectoryW(wide(&cache_directory).as_ptr(), null());
    }
    let _ = crate::write_file(&cache, &bytes);
    Ok(Discovery {
        index,
        cached: false,
        time_us: elapsed_us(start),
        cache_bytes: bytes.len(),
    })
}

impl core::fmt::Debug for Mapping {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Mapping")
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}
