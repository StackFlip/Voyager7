//! Original kernel32, kernelbase and user32 addresses of every API the hook replaces.
//!
//! The patcher writes a replacement into an IAT slot only when the slot still holds the
//! API's original address. Looking those originals up (`GetModuleHandleW`,
//! `GetProcAddress`) takes the loader lock on Win7, so it must never happen while the
//! patcher holds its own patch lock: a thread that is loading a DLL already holds the
//! loader lock, and a `LoadLibrary` call from that DLL's initialization (the CLR's
//! `CorDllMain` reading a version resource through VERSION.dll) re-patches through our
//! hooked `LoadLibrary` and waits for the patch lock. Taking the two locks in opposite
//! orders on two threads hung PowerShell 5.1 at startup. The originals are therefore
//! resolved once, before the first patch, and the patcher only reads this table.
use core::sync::atomic::{AtomicUsize, Ordering};

/// The libraries that export each original: kernel32, kernelbase and user32.
pub const LIBRARIES: usize = 3;
/// user32's index. Unlike the other two it may not be loaded when the hook starts,
/// so it can be resolved later on its own ([`Originals::fill_library`]).
pub const USER32: usize = 2;

/// Every kernel32 and user32 API the hook replaces, by import name.
pub const REPLACED: &[&[u8]] = &[
    b"WriteConsoleOutputW",
    b"WriteConsoleOutputA",
    b"WriteConsoleOutputCharacterW",
    b"WriteConsoleOutputCharacterA",
    b"WriteConsoleOutputAttribute",
    b"ReadConsoleOutputW",
    b"ReadConsoleOutputA",
    b"ReadConsoleOutputCharacterW",
    b"ReadConsoleOutputCharacterA",
    b"ReadConsoleOutputAttribute",
    b"SetConsoleWindowInfo",
    b"SetConsoleScreenBufferInfoEx",
    b"ScrollConsoleScreenBufferW",
    b"ScrollConsoleScreenBufferA",
    b"FillConsoleOutputCharacterW",
    b"FillConsoleOutputCharacterA",
    b"FillConsoleOutputAttribute",
    b"SetConsoleCursorPosition",
    b"SetConsoleCursorInfo",
    b"SetConsoleTextAttribute",
    b"GetConsoleScreenBufferInfo",
    b"GetConsoleScreenBufferInfoEx",
    b"ReadConsoleW",
    b"ReadConsoleA",
    b"ReadConsoleInputW",
    b"ReadConsoleInputA",
    b"ReadFile",
    b"WriteConsoleW",
    b"WriteConsoleA",
    b"SetCurrentDirectoryW",
    b"SetCurrentDirectoryA",
    b"CreateConsoleScreenBuffer",
    b"SetConsoleActiveScreenBuffer",
    b"CreateFileW",
    b"CreateFileA",
    b"CreateProcessW",
    b"CreateProcessA",
    b"SetConsoleMode",
    b"GetConsoleMode",
    b"WriteFile",
    b"CloseHandle",
    b"SetStdHandle",
    b"FreeConsole",
    b"AttachConsole",
    b"AllocConsole",
    b"DuplicateHandle",
    b"SetConsoleScreenBufferSize",
    b"GetProcAddress",
    b"LoadLibraryA",
    b"LoadLibraryW",
    b"LoadLibraryExA",
    b"LoadLibraryExW",
    b"ShowWindow",
    b"ShowWindowAsync",
    b"SetWindowPos",
];
const COUNT: usize = REPLACED.len();
/// Longest name plus its terminating NUL.
const NAME_MAX: usize = 32;

/// Original addresses per replaced API and library; zero where a library lacks the export.
#[derive(Debug)]
pub struct Originals {
    addresses: [[AtomicUsize; LIBRARIES]; COUNT],
}
impl Default for Originals {
    fn default() -> Self {
        Self::new()
    }
}
impl Originals {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            addresses: [const { [const { AtomicUsize::new(0) }; LIBRARIES] }; COUNT],
        }
    }
    /// Resolve every replaced API in every library through `lookup(library, name)`, where
    /// `name` is NUL-terminated. Call this once, before any slot is patched and while no
    /// hook lock is held.
    pub fn fill(&self, mut lookup: impl FnMut(usize, &[u8]) -> usize) {
        for library in 0..LIBRARIES {
            self.fill_library(library, |name| lookup(library, name));
        }
    }
    /// Resolve every replaced API in one library through `lookup(name)`, leaving the
    /// other libraries' originals as they are. The same rule as [`Self::fill`]: no
    /// hook lock may be held.
    pub fn fill_library(&self, library: usize, mut lookup: impl FnMut(&[u8]) -> usize) {
        for (name, addresses) in REPLACED.iter().zip(&self.addresses) {
            let mut terminated = [0; NAME_MAX];
            let Some(destination) = terminated.get_mut(..name.len()) else {
                continue;
            };
            destination.copy_from_slice(name);
            let Some(terminated) = terminated.get(..=name.len()) else {
                continue;
            };
            if let Some(address) = addresses.get(library) {
                address.store(lookup(terminated), Ordering::Release);
            }
        }
    }
    /// The originals of a replaced API, or `None` for an API the hook leaves alone.
    #[must_use]
    pub fn get(&self, name: &[u8]) -> Option<[usize; LIBRARIES]> {
        let index = REPLACED.iter().position(|replaced| *replaced == name)?;
        let addresses = self.addresses.get(index)?;
        let resolved: [usize; LIBRARIES] = core::array::from_fn(|library| {
            addresses
                .get(library)
                .map_or(0, |address| address.load(Ordering::Acquire))
        });
        resolved
            .iter()
            .any(|address| *address != 0)
            .then_some(resolved)
    }
    /// Whether `address` is one of `name`'s originals. Zero never is.
    #[must_use]
    pub fn is_original(&self, name: &[u8], address: usize) -> bool {
        address != 0
            && self
                .get(name)
                .is_some_and(|originals| originals.contains(&address))
    }
}

#[cfg(test)]
mod tests {
    use super::{NAME_MAX, REPLACED};
    #[test]
    fn every_name_fits_the_terminated_buffer() {
        assert!(REPLACED.iter().all(|name| name.len() < NAME_MAX));
    }
}
