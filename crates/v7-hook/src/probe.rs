//! Interactive-session development probe; never runs against the owner's console.
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;

#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: A probe assertion failure terminates only this probe process.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}

#[cfg(windows)]
mod windows {
    use core::mem::transmute;
    use v7_hook::{initialization::Initialization, protocol::Kind, transport::Endpoint};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, WriteFile},
        System::{
            Console::{AllocConsole, FreeConsole, GetStdHandle, STD_OUTPUT_HANDLE, WriteConsoleW},
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Threading::{ExitProcess, GetCurrentProcessId},
        },
    };
    type Initialize = unsafe extern "system" fn(*mut Initialization) -> u32;
    type Write = unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *const u16,
        u32,
        *mut u32,
        *const core::ffi::c_void,
    ) -> i32;

    pub fn run() -> Result<Initialization, u32> {
        // SAFETY: Detach only this probe from its scheduled-task parent's console; create our own.
        unsafe {
            FreeConsole();
            if AllocConsole() == 0 {
                return Err(GetLastError());
            }
        }
        let (mut listener, names) = Endpoint::listen().map_err(|_| 1001_u32)?;
        // SAFETY: The checked development artifact is loaded by absolute path.
        let module = unsafe { LoadLibraryW(windows_sys::w!("C:\\v7\\h8\\v7-hook.dll")) };
        if module.is_null() {
            return Err(1002);
        }
        // SAFETY: The DLL entry has our documented, versioned initialization ABI.
        let initialize: Initialize = unsafe {
            transmute(
                GetProcAddress(module, c"Voyager7HookInitialize".as_ptr().cast())
                    .ok_or(1003_u32)?,
            )
        };
        // SAFETY: GetCurrentProcessId has no preconditions.
        let mut configuration =
            Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
        // SAFETY: Local, initialized argument remains live and writable until the call returns.
        unsafe {
            initialize(&raw mut configuration);
        }
        if configuration.slots == 0 {
            return Err(1004);
        }
        // SAFETY: Fresh console owns the output handle; the source and output count are valid.
        unsafe {
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            let text = [0x010a_u16, 0x020a, 10];
            let mut accepted = 0;
            if WriteConsoleW(
                output,
                text.as_ptr(),
                3,
                &raw mut accepted,
                core::ptr::null(),
            ) == 0
            {
                return Err(1005);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1006_u32)?
                .ok_or(1007_u32)?;
            if record.kind != Kind::LineFeeds as u32 || record.line_feeds != 1 {
                return Err(1008);
            }
            let kernel = GetModuleHandleW(windows_sys::w!("kernel32.dll"));
            let dynamic: Write = transmute(
                GetProcAddress(kernel, c"WriteConsoleW".as_ptr().cast()).ok_or(1009_u32)?,
            );
            if dynamic(
                output,
                text.as_ptr(),
                3,
                &raw mut accepted,
                core::ptr::null(),
            ) == 0
            {
                return Err(1010);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1011_u32)?
                .ok_or(1012_u32)?;
            if record.kind != Kind::LineFeeds as u32 || record.line_feeds != 1 {
                return Err(1013);
            }
        }
        loader_probe(&mut listener)?;
        Ok(configuration)
    }
    fn loader_probe(listener: &mut Endpoint) -> Result<(), u32> {
        // SAFETY: This own-code checked DLL writes one LF in DllMain, then one in AfterLoad.
        unsafe {
            let late = LoadLibraryW(windows_sys::w!("C:\\v7\\h8\\late-writer.dll"));
            if late.is_null() {
                return Err(1015);
            }
            let initializer_seen = match listener.receive(0) {
                Ok(Some(_)) => true,
                Ok(None) | Err(v7_hook::transport::Error::Timeout) => false,
                Err(_) => return Err(1016),
            };
            let after: unsafe extern "system" fn() -> u32 =
                transmute(GetProcAddress(late, c"AfterLoad".as_ptr().cast()).ok_or(1017_u32)?);
            if after() == 0 {
                return Err(1018);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1019_u32)?
                .ok_or(1020_u32)?;
            if record.kind != Kind::LineFeeds as u32 || record.line_feeds != 1 {
                return Err(1021);
            }
            if !initializer_seen {
                return Err(1014);
            }
        }
        Ok(())
    }
    pub fn save(result: &Result<Initialization, u32>) {
        let mut bytes = [0; 512];
        let mut length = 0;
        append(
            &mut bytes,
            &mut length,
            b"status,modules,slots,failures,error\r\n",
        );
        let values = match result {
            Ok(r) => [r.status, r.modules, r.slots, r.failures, 0],
            Err(e) => [0, 0, 0, 0, *e],
        };
        for value in values {
            number(&mut bytes, &mut length, value);
            append(&mut bytes, &mut length, b",");
        }
        append(&mut bytes, &mut length, b"\r\n");
        // SAFETY: Write only our task's result file, with bounded initialized bytes.
        unsafe {
            let file = CreateFileW(
                windows_sys::w!("C:\\v7\\h8\\probe.csv"),
                0x4000_0000,
                0,
                core::ptr::null(),
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            );
            if file == INVALID_HANDLE_VALUE {
                ExitProcess(98);
            }
            let mut written = 0;
            WriteFile(
                file,
                bytes.as_ptr(),
                u32::try_from(length).unwrap_or(0),
                &raw mut written,
                core::ptr::null_mut(),
            );
            CloseHandle(file);
        }
    }
    fn append(bytes: &mut [u8], length: &mut usize, text: &[u8]) {
        if let Some(output) = bytes.get_mut(*length..*length + text.len()) {
            output.copy_from_slice(text);
            *length += text.len();
        }
    }
    fn number(bytes: &mut [u8], length: &mut usize, mut value: u32) {
        let mut digits = [0; 10];
        let mut count = 0;
        loop {
            if let Some(digit) = digits.get_mut(count) {
                *digit = u8::try_from(value % 10).unwrap_or(0) + b'0';
            }
            count += 1;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        for digit in digits.iter().take(count).rev() {
            append(bytes, length, &[*digit]);
        }
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    let result = windows::run();
    windows::save(&result);
    // SAFETY: Exit only our probe, after flushing the synchronous result write.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(u32::from(result.is_err())) }
}
