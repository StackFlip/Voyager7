//! Documented console title polling and the cwd notice consumer. No prompt parsing.
use alloc::{string::String, vec, vec::Vec};
use core::fmt::Write;
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    System::Console::GetConsoleTitleW,
};

pub(super) struct Metadata {
    title: Vec<u16>,
    scratch: Vec<u16>,
    length: usize,
    claims: u64,
    shell: v7_backend_scraper::title::ShellTitle,
    shown: Vec<u16>,
    output: String,
}
impl Metadata {
    pub(super) fn new(pipe: windows_sys::Win32::Foundation::HANDLE) -> Result<Self, u32> {
        let mut state = Self {
            title: vec![0; 32768],
            scratch: vec![0; 32768],
            length: usize::MAX,
            claims: 0,
            shell: v7_backend_scraper::title::ShellTitle::default(),
            shown: Vec::with_capacity(32768),
            output: String::with_capacity(131_080),
        };
        let cwd = v7_platform_windows::ipc::absolute_directory(".")?;
        let notice = v7_backend_scraper::notices::CwdNotice::parse(cwd.as_bytes()).ok_or(87_u32)?;
        write!(state.output, "{notice}").map_err(|_| 87_u32)?;
        crate::scraper::send(pipe, 0, state.output.as_bytes())?;
        Ok(state)
    }
    pub(super) fn refresh(
        &mut self,
        pipe: windows_sys::Win32::Foundation::HANDLE,
        foreground: (u64, bool),
    ) -> Result<(), u32> {
        // SAFETY: Console title limit is 64 KiB including its terminator.
        let count = unsafe {
            SetLastError(0);
            GetConsoleTitleW(self.scratch.as_mut_ptr(), 32768)
        } as usize;
        if count == 0 {
            let error = unsafe { GetLastError() };
            if error != 0 {
                return Err(error);
            }
        }
        if count >= self.scratch.len() {
            return Err(87);
        }
        if self.length == count
            && self.claims == foreground.0
            && self.title.get(..count) == self.scratch.get(..count)
        {
            return Ok(());
        }
        // A shell at its prompt is named by its directory, not by the command that launched it.
        let shown = self.shell.display(
            self.scratch.get(..count).ok_or(87_u32)?,
            foreground.0,
            foreground.1,
            &mut self.shown,
        );
        self.output.clear();
        self.output.push_str("\x1b]2;");
        Self::encode(&mut self.output, shown)?;
        self.output.push_str("\x1b\\");
        crate::scraper::send(pipe, 0, self.output.as_bytes())?;
        self.title.copy_from_slice(&self.scratch);
        self.length = count;
        self.claims = foreground.0;
        Ok(())
    }
    fn encode(output: &mut String, title: &[u16]) -> Result<(), u32> {
        for point in char::decode_utf16(title.iter().copied()) {
            let point = point.unwrap_or(char::REPLACEMENT_CHARACTER);
            if !point.is_control() {
                output.write_char(point).map_err(|_| 87_u32)?;
            }
        }
        Ok(())
    }
}

/// A console normally starts with its shell's executable name, never the private agent's.
pub(super) fn initialize_title(command: &str) -> Result<(), u32> {
    let command = command.trim();
    let name = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"').map_or(rest, |(name, _)| name)
    } else {
        command.split_whitespace().next().unwrap_or("")
    };
    let title: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Terminated buffer remains live for the synchronous console call.
    if unsafe { windows_sys::Win32::System::Console::SetConsoleTitleW(title.as_ptr()) } == 0 {
        return Err(unsafe { windows_sys::Win32::Foundation::GetLastError() });
    }
    Ok(())
}
