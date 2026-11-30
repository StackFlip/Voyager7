//! Windows support for shell profiles (ADR 0013): the probe detection reads
//! through, profile icons and running a profile as Administrator.
//!
//! Every call here is from the UI thread. Detection reads the environment,
//! file attributes, one folder listing and a few registry strings; icons are
//! read on first use and kept for the life of the process.
// Win32 sizes and indices are C integers.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
use crate::look::wide;
use alloc::{string::String, vec::Vec};
use core::{
    ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
};
use v7_core::profile_detect::{LISTING_MAX, Probe};
use v7_core::profiles::{Detected, Icon};
use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic,
        FindExSearchLimitToDirectories, FindFirstFileExW, FindNextFileW, GetDriveTypeW,
        GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SearchPathW, WIN32_FIND_DATAW,
    },
    System::{
        Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ,
            RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
        },
        Threading::GetCurrentThreadId,
    },
    UI::{
        Shell::{SHDefExtractIconW, ShellExecuteW},
        WindowsAndMessaging::HICON,
    },
};

/// `GetDriveTypeW`'s remote drive: never touched by detection.
const DRIVE_REMOTE: u32 = 4;
/// At most this many icons are kept (64 profiles at two sizes).
const ICONS_MAX: usize = 128;

/// What detection reads on this Windows system. Drive types are read once
/// per letter: `GetDriveTypeW` costs more than the file check itself.
#[derive(Debug, Default)]
pub struct WindowsProbe {
    /// Bit N: drive letter N has been checked; bit 32 + N: it is remote.
    drives: core::cell::Cell<u64>,
}
impl WindowsProbe {
    fn remote(&self, path: &str) -> bool {
        let Some(letter) = path
            .as_bytes()
            .first()
            .filter(|_| path.as_bytes().get(1) == Some(&b':'))
            .map(u8::to_ascii_uppercase)
            .filter(u8::is_ascii_uppercase)
        else {
            return false;
        };
        let bit = u32::from(letter - b'A');
        let drives = self.drives.get();
        if drives & (1 << bit) == 0 {
            let remote = u64::from(remote(path)) << (32 + bit);
            self.drives.set(drives | (1 << bit) | remote);
        }
        self.drives.get() & (1 << (32 + bit)) != 0
    }
}
impl Probe for WindowsProbe {
    fn env(&self, name: &str) -> String {
        environment(name)
    }
    fn file(&self, path: &str) -> bool {
        if path.starts_with(r"\\") || self.remote(path) {
            return false;
        }
        // SAFETY: A terminated path; the call only reads it.
        let attributes = unsafe { GetFileAttributesW(wide(path).as_ptr()) };
        attributes != INVALID_FILE_ATTRIBUTES && attributes & FILE_ATTRIBUTE_DIRECTORY == 0
    }
    fn folders(&self, path: &str) -> Vec<String> {
        folders(path)
    }
    fn registry(&self, key: &str, value: &str) -> Option<String> {
        let key = Key::open(key)?;
        key.string(value)
    }
    fn subkeys(&self, key: &str) -> Vec<String> {
        Key::open(key).map_or_else(Vec::new, |key| key.subkeys())
    }
    fn build(&self) -> u32 {
        crate::caption::build()
    }
    fn files(&self, folder: &str, extension: &str) -> Vec<String> {
        list(folder, &alloc::format!("*{extension}"), false)
            .into_iter()
            .filter(|name| {
                name.len() > extension.len()
                    && name
                        .get(name.len() - extension.len()..)
                        .is_some_and(|tail| tail.eq_ignore_ascii_case(extension))
            })
            .collect()
    }
    fn read(&self, path: &str, max: usize) -> Option<Vec<u8>> {
        if path.starts_with(r"\\") || self.remote(path) {
            return None;
        }
        crate::files::read_file_max(path, max).ok()
    }
}

/// The installed shells, Command Prompt first; Command Prompt only when
/// `all` is false (`v7-profile-detect = false`).
#[must_use]
pub fn detect(all: bool) -> Vec<Detected> {
    let start = crate::fonts::ticks();
    let found = v7_core::profile_detect::windows(&WindowsProbe::default(), all);
    DETECT_US.store(
        u32::try_from(crate::fonts::elapsed_us(start)).unwrap_or(u32::MAX),
        Ordering::Relaxed,
    );
    found
}
static DETECT_US: AtomicU32 = AtomicU32::new(0);

/// What Windows Terminal's JSON fragments add (ADR 0019); nothing before
/// Windows 10. Reads only files and registry strings.
#[must_use]
pub fn fragments() -> v7_core::wt_fragments::Fragments {
    let start = crate::fonts::ticks();
    let probe = WindowsProbe::default();
    let files = v7_core::wt_fragments::locate(&probe);
    let found = v7_core::wt_fragments::read(&probe, files);
    FRAGMENTS_US.store(
        u32::try_from(crate::fonts::elapsed_us(start)).unwrap_or(u32::MAX),
        Ordering::Relaxed,
    );
    found
}
static FRAGMENTS_US: AtomicU32 = AtomicU32::new(0);
/// How long the last fragment read took, in microseconds.
#[must_use]
pub fn fragments_us() -> u32 {
    FRAGMENTS_US.load(Ordering::Relaxed)
}
/// How long the last detection took, in microseconds (NOTES, the Inspector).
#[must_use]
pub fn detect_us() -> u32 {
    DETECT_US.load(Ordering::Relaxed)
}

/// An environment variable, empty when unset. Most fit the first buffer.
fn environment(name: &str) -> String {
    use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
    let name = wide(name);
    let mut buffer = alloc::vec![0_u16; 512];
    for _ in 0..2 {
        // SAFETY: A terminated name; the output holds `buffer.len()` units.
        let count = unsafe {
            GetEnvironmentVariableW(name.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
        } as usize;
        if count < buffer.len() {
            return String::from_utf16_lossy(buffer.get(..count).unwrap_or(&[]));
        }
        // Too small: `count` is the size needed, terminator included.
        buffer.resize(count.min(32_768), 0);
    }
    String::new()
}
/// Whether a drive-letter path is on a network drive.
fn remote(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.get(1) != Some(&b':') {
        return false;
    }
    let Some(letter) = path.get(..2) else {
        return false;
    };
    let root = wide(&alloc::format!("{letter}\\"));
    // SAFETY: A terminated root path.
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
}

/// The profiles in `folder`: its `*.ghostty` file names without the
/// extension, sorted without regard to case, at most `PROFILES_MAX`.
#[must_use]
pub fn files(folder: &str) -> Vec<String> {
    let extension = v7_core::profiles::FILE_EXTENSION;
    let mut names: Vec<String> = list(folder, &alloc::format!("*{extension}"), false)
        .into_iter()
        .filter_map(|name| {
            let cut = name.len().checked_sub(extension.len())?;
            let (stem, tail) = (name.get(..cut)?, name.get(cut..)?);
            tail.eq_ignore_ascii_case(extension)
                .then(|| String::from(stem))
        })
        .collect();
    v7_core::sort::by_key(&mut names, |name| name.to_lowercase());
    names.truncate(v7_core::profiles::PROFILES_MAX);
    names
}
fn folders(path: &str) -> Vec<String> {
    list(path, "*", true)
}
/// Names in `path` matching `pattern`: folders, or files.
fn list(path: &str, pattern: &str, folders: bool) -> Vec<String> {
    let mut found = Vec::new();
    if path.is_empty() || path.starts_with(r"\\") || remote(path) {
        return found;
    }
    let pattern = wide(&v7_core::profile_detect::join(path, pattern));
    // SAFETY: Plain C output struct; FindExInfoBasic and LARGE_FETCH exist on
    // Windows 7; the handle is closed below.
    unsafe {
        let mut data: WIN32_FIND_DATAW = core::mem::zeroed();
        let handle = FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            (&raw mut data).cast(),
            if folders {
                FindExSearchLimitToDirectories
            } else {
                windows_sys::Win32::Storage::FileSystem::FindExSearchNameMatch
            },
            ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        );
        if handle == INVALID_HANDLE_VALUE {
            return found;
        }
        for _ in 0..LISTING_MAX * 2 {
            if (data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) == folders {
                let length = data.cFileName.iter().position(|&c| c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(data.cFileName.get(..length).unwrap_or(&[]));
                if name != "." && name != ".." && found.len() < LISTING_MAX {
                    found.push(name);
                }
            }
            if FindNextFileW(handle, &raw mut data) == 0 {
                break;
            }
        }
        FindClose(handle);
    }
    found
}

/// An open registry key, closed on drop.
struct Key(HKEY);
impl Key {
    /// `HKLM\…` or `HKCU\…`.
    fn open(path: &str) -> Option<Self> {
        let (root, rest) = path.split_once('\\')?;
        let root = match root {
            "HKLM" => HKEY_LOCAL_MACHINE,
            "HKCU" => HKEY_CURRENT_USER,
            _ => return None,
        };
        let mut key = ptr::null_mut();
        // SAFETY: A predefined root, a terminated subkey and a live output.
        let status = unsafe { RegOpenKeyExW(root, wide(rest).as_ptr(), 0, KEY_READ, &raw mut key) };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }
    fn string(&self, value: &str) -> Option<String> {
        let name = wide(value);
        let mut buffer = [0_u16; 1024];
        let mut size = (buffer.len() * 2) as u32;
        let mut kind = 0;
        // SAFETY: The open key; the output buffer is `size` bytes.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                ptr::null(),
                &raw mut kind,
                buffer.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        if status != ERROR_SUCCESS || (kind != REG_SZ && kind != REG_EXPAND_SZ) {
            return None;
        }
        let units = (size as usize / 2).min(buffer.len());
        let text = buffer.get(..units)?;
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(text.get(..end)?))
    }
    fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0..LISTING_MAX as u32 {
            let mut buffer = [0_u16; 256];
            let mut length = buffer.len() as u32;
            // SAFETY: The open key; the name buffer holds `length` units.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    buffer.as_mut_ptr(),
                    &raw mut length,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(
                buffer.get(..length as usize).unwrap_or(&[]),
            ));
        }
        names
    }
}
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: The key was opened by `open` and is closed once.
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

/// Read icons, keyed by path, index and size. Owned by the UI thread.
struct Icons {
    thread: u32,
    entries: Vec<(String, i32, i32, HICON)>,
}
static ICONS: AtomicPtr<Icons> = AtomicPtr::new(ptr::null_mut());

/// A profile's icon at `size` pixels, or null when it cannot be read (the
/// caller draws Voyager7's own). The handle stays owned by the cache.
/// # Panics
/// When called from a thread other than the first caller's (the UI thread).
#[must_use]
pub fn icon(icon: &Icon, size: i32) -> HICON {
    // SAFETY: GetCurrentThreadId has no preconditions.
    let thread = unsafe { GetCurrentThreadId() };
    let mut cache = ICONS.load(Ordering::Relaxed);
    if cache.is_null() {
        cache = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(Icons {
            thread,
            entries: Vec::with_capacity(16),
        }));
        ICONS.store(cache, Ordering::Relaxed);
    }
    // SAFETY: The cache is created once, never freed, and only this thread
    // (asserted) reads or changes it, never re-entrantly.
    let cache = unsafe { &mut *cache };
    assert!(cache.thread == thread);
    if let Some((.., handle)) = cache
        .entries
        .iter()
        .find(|(path, index, at, _)| *at == size && *index == icon.index && *path == icon.path)
    {
        return *handle;
    }
    let handle = extract(&icon.path, icon.index, size);
    if cache.entries.len() < ICONS_MAX {
        cache
            .entries
            .push((icon.path.clone(), icon.index, size, handle));
    }
    handle
}
/// Icon pixels for the tab strip, read once per icon and size.
struct Pixels {
    thread: u32,
    entries: Vec<(
        String,
        i32,
        i32,
        Option<alloc::rc::Rc<v7_tab_strip::IconPixels>>,
    )>,
}
static PIXELS: AtomicPtr<Pixels> = AtomicPtr::new(ptr::null_mut());
/// A profile icon as straight-alpha RGBA at `size` pixels, for the tab
/// strip; None when it cannot be read.
/// # Panics
/// When called from a thread other than the first caller's (the UI thread).
#[must_use]
pub fn icon_pixels(icon: &Icon, size: i32) -> Option<alloc::rc::Rc<v7_tab_strip::IconPixels>> {
    // SAFETY: GetCurrentThreadId has no preconditions.
    let thread = unsafe { GetCurrentThreadId() };
    let mut cache = PIXELS.load(Ordering::Relaxed);
    if cache.is_null() {
        cache = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(Pixels {
            thread,
            entries: Vec::with_capacity(16),
        }));
        PIXELS.store(cache, Ordering::Relaxed);
    }
    // SAFETY: Created once, never freed, used only by this thread (asserted)
    // and never re-entrantly.
    let cache = unsafe { &mut *cache };
    assert!(cache.thread == thread);
    if let Some((.., pixels)) = cache
        .entries
        .iter()
        .find(|(path, index, at, _)| *at == size && *index == icon.index && *path == icon.path)
    {
        return pixels.clone();
    }
    let handle = self::icon(icon, size);
    let pixels = rgba(handle, size).map(|rgba| {
        alloc::rc::Rc::new(v7_tab_strip::IconPixels {
            size: size as u32,
            rgba,
        })
    });
    if cache.entries.len() < ICONS_MAX {
        cache
            .entries
            .push((icon.path.clone(), icon.index, size, pixels.clone()));
    }
    pixels
}
/// An icon's colour image as straight-alpha RGBA, `size` x `size`. Icons
/// without an alpha channel take it from their mask.
fn rgba(icon: HICON, size: i32) -> Option<Vec<u8>> {
    use windows_sys::Win32::{
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
            ReleaseDC,
        },
        UI::WindowsAndMessaging::{GetIconInfo, ICONINFO},
    };
    if icon.is_null() || size <= 0 {
        return None;
    }
    let count = (size * size) as usize;
    let mut color = alloc::vec![0_u8; count * 4];
    let mut mask = alloc::vec![0_u8; count * 4];
    // SAFETY: A live icon; GetIconInfo's bitmaps are ours to delete; each
    // GetDIBits writes at most `size` rows of 32-bit pixels into its buffer.
    unsafe {
        let mut info: ICONINFO = core::mem::zeroed();
        if GetIconInfo(icon, &raw mut info) == 0 {
            return None;
        }
        let mut header: BITMAPINFO = core::mem::zeroed();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..core::mem::zeroed()
        };
        let dc = GetDC(ptr::null_mut());
        let rows = size as u32;
        let read_color = !info.hbmColor.is_null()
            && GetDIBits(
                dc,
                info.hbmColor,
                0,
                rows,
                color.as_mut_ptr().cast(),
                &raw mut header,
                DIB_RGB_COLORS,
            ) != 0;
        let read_mask = !info.hbmMask.is_null()
            && GetDIBits(
                dc,
                info.hbmMask,
                0,
                rows,
                mask.as_mut_ptr().cast(),
                &raw mut header,
                DIB_RGB_COLORS,
            ) != 0;
        ReleaseDC(ptr::null_mut(), dc);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        if !read_color {
            return None;
        }
        let alpha = color
            .chunks_exact(4)
            .any(|p| p.get(3).is_some_and(|a| *a != 0));
        for (pixel, mask) in color.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
            pixel.swap(0, 2);
            if !alpha {
                let transparent = read_mask && mask.first().is_some_and(|m| *m != 0);
                if let Some(a) = pixel.get_mut(3) {
                    *a = if transparent { 0 } else { 255 };
                }
            }
        }
    }
    Some(color)
}
/// The file an icon is read from, terminated: `%VAR%` expanded and a name
/// without a folder looked up on `PATH`. None for a network path, which is
/// never read (it can hang).
fn icon_path(path: &str) -> Option<Vec<u16>> {
    let path = expand(path);
    if path.starts_with(r"\\") || remote(&path) {
        return None;
    }
    if path.contains(['\\', '/']) {
        Some(wide(&path))
    } else {
        search(&path)
    }
}
/// The local file and index Explorer reads `icon` from (a jump list's
/// links), or None when there is none.
#[must_use]
pub fn icon_file(icon: &Icon) -> Option<(String, i32)> {
    let found = icon_path(&icon.path)?;
    let end = found
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(found.len());
    Some((String::from_utf16_lossy(found.get(..end)?), icon.index))
}
/// Read one icon; a name without a folder is looked up on `PATH`.
pub(crate) fn extract(path: &str, index: i32, size: i32) -> HICON {
    let Some(found) = icon_path(path) else {
        return ptr::null_mut();
    };
    if path.len() > 4
        && path
            .get(path.len() - 4..)
            .is_some_and(|e| e.eq_ignore_ascii_case(".png"))
    {
        return png(&expand(path), size);
    }
    let mut handle = ptr::null_mut();
    let sizes = (size as u32 & 0xffff) | ((size as u32 & 0xffff) << 16);
    // SAFETY: A terminated path and one live output; the handle is owned by
    // the cache (or destroyed by the caller of a failed insert).
    let status = unsafe {
        SHDefExtractIconW(
            found.as_ptr(),
            index,
            0,
            &raw mut handle,
            ptr::null_mut(),
            sizes,
        )
    };
    if status == 0 { handle } else { ptr::null_mut() }
}
/// A PNG image as an icon (a fragment's packaged icon, ADR 0019): Windows
/// Vista and later decode PNG icon resources themselves.
fn png(path: &str, size: i32) -> HICON {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};
    const PNG_BYTES_MAX: usize = 1024 * 1024;
    let Ok(bytes) = crate::files::read_file_max(path, PNG_BYTES_MAX) else {
        return ptr::null_mut();
    };
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return ptr::null_mut();
    }
    // SAFETY: The buffer is live for the call and `len` bytes long; 0x30000
    // is the icon format version every Windows since 3.0 takes.
    unsafe {
        CreateIconFromResourceEx(
            bytes.as_ptr(),
            bytes.len() as u32,
            1,
            0x0003_0000,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    }
}
/// `%VAR%` expanded as Windows does.
#[must_use]
pub fn expand(text: &str) -> String {
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
    if !text.contains('%') {
        return text.into();
    }
    let source = wide(text);
    let mut buffer = alloc::vec![0_u16; 2048];
    // SAFETY: A terminated source; the output holds `buffer.len()` units.
    let length = unsafe {
        ExpandEnvironmentStringsW(source.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
    } as usize;
    if length == 0 || length > buffer.len() {
        return text.into();
    }
    // The count includes the terminator.
    String::from_utf16_lossy(buffer.get(..length - 1).unwrap_or(&[]))
}
/// `SearchPathW` with the default `.exe` extension.
fn search(name: &str) -> Option<Vec<u16>> {
    let mut buffer = alloc::vec![0_u16; 1024];
    // SAFETY: Terminated inputs; the output holds `buffer.len()` units.
    let length = unsafe {
        SearchPathW(
            ptr::null(),
            wide(name).as_ptr(),
            windows_sys::w!(".exe"),
            buffer.len() as u32,
            buffer.as_mut_ptr(),
            ptr::null_mut(),
        )
    } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    buffer.truncate(length);
    buffer.push(0);
    Some(buffer)
}
/// Whether this process already runs as Administrator: an elevated token,
/// or UAC off for an administrator.
#[must_use]
pub fn elevated() -> bool {
    crate::elevation::elevated()
}

/// Start another Voyager7 as Administrator with `arguments` (the UAC
/// prompt). False when it could not start or the user declined.
#[must_use]
pub fn run_elevated(owner: Option<&crate::Window>, arguments: &str) -> bool {
    let owner = owner.map_or(ptr::null_mut(), crate::Window::handle);
    let Ok(executable) = crate::ipc::executable_path() else {
        return false;
    };
    let executable = wide(&executable);
    let arguments = wide(arguments);
    // SAFETY: Terminated strings that outlive the call; the owner is this
    // thread's window (or null).
    let result = unsafe {
        ShellExecuteW(
            owner,
            windows_sys::w!("runas"),
            executable.as_ptr(),
            arguments.as_ptr(),
            ptr::null(),
            1,
        )
    };
    result as usize > 32
}
