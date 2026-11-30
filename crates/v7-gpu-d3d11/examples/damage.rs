//! Compare retained windowed WARP frames with forced full offscreen redraws.
#![allow(clippy::cast_precision_loss, clippy::indexing_slicing)]
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
extern crate alloc;
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/heap.rs"]
mod heap;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;
#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: Terminate only this diagnostic process.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}
// Prebuilt alloc can reference unwinding even though this probe aborts panics.
#[cfg(windows)]
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {
    // SAFETY: Unwinding is unsupported; terminate this diagnostic process.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(102) }
}
#[cfg(windows)]
#[unsafe(no_mangle)]
extern "C" fn _Unwind_Resume() -> ! {
    // SAFETY: Unwinding is unsupported; terminate this diagnostic process.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(103) }
}
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    let result = probe::run();
    let message = match &result {
        Ok(()) => alloc::string::String::from(
            "PASS: 200 changing frames, repeated Presents, resize, atlas change, device loss; zero pixel differences\r\n",
        ),
        Err(error) => alloc::format!("FAIL: {error}\r\n"),
    };
    // SAFETY: The inherited output handle and message cover the requested bytes.
    unsafe {
        let mut written = 0;
        windows_sys::Win32::Storage::FileSystem::WriteFile(
            windows_sys::Win32::System::Console::GetStdHandle(
                windows_sys::Win32::System::Console::STD_OUTPUT_HANDLE,
            ),
            message.as_ptr(),
            u32::try_from(message.len()).unwrap_or(0),
            &raw mut written,
            core::ptr::null_mut(),
        );
        windows_sys::Win32::System::Threading::ExitProcess(u32::from(result.is_err()));
    }
}

#[cfg(windows)]
mod probe {
    use alloc::{format, string::String, vec, vec::Vec};
    use core::ptr;
    use v7_gpu_d3d11::{ATLAS_SIZE, Instance, Renderer};
    use windows_sys::Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW,
            WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        },
    };
    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: The probe owns this live HWND on its creating thread.
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
    fn window() -> Result<Window, String> {
        // SAFETY: GetCurrentProcessId has no preconditions.
        let pid = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
        let class: Vec<u16> = format!("B9DamageGpu{pid}")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: Class strings survive creation; the system owns DefWindowProcW.
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let descriptor = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..WNDCLASSW::default()
            };
            if RegisterClassW(&raw const descriptor) == 0 {
                return Err("RegisterClassW".into());
            }
            let handle = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                60,
                60,
                400,
                360,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if handle.is_null() {
                return Err("CreateWindowExW".into());
            }
            Ok(Window(handle))
        }
    }
    fn d3d<T>(result: Result<T, i32>) -> Result<T, String> {
        result.map_err(|code| format!("D3D {code:08x}"))
    }
    struct Dump(windows_sys::Win32::Foundation::HANDLE);
    impl Dump {
        fn open() -> Result<Self, String> {
            use windows_sys::{
                Win32::{
                    Storage::FileSystem::{CREATE_ALWAYS, CreateFileW},
                    System::Environment::GetEnvironmentVariableW,
                },
                w,
            };
            let mut path = [0_u16; 2048];
            // SAFETY: Environment and file calls receive bounded, live buffers.
            unsafe {
                let count = GetEnvironmentVariableW(w!("V7_GPU_DUMP"), path.as_mut_ptr(), 2048);
                if count == 0 {
                    return Ok(Self(ptr::null_mut()));
                }
                if count >= 2048 {
                    return Err("dump path too long".into());
                }
                let file = CreateFileW(
                    path.as_ptr(),
                    0x4000_0000,
                    0,
                    ptr::null(),
                    CREATE_ALWAYS,
                    0,
                    ptr::null_mut(),
                );
                if file == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
                    return Err("dump open".into());
                }
                Ok(Self(file))
            }
        }
        fn write(&self, pixels: &[u8]) -> Result<(), String> {
            if self.0.is_null() {
                return Ok(());
            }
            let length = u32::try_from(pixels.len()).map_err(|_| "dump size")?;
            let mut written = 0;
            // SAFETY: The owned file and complete pixel slice stay live during writing.
            if unsafe {
                windows_sys::Win32::Storage::FileSystem::WriteFile(
                    self.0,
                    pixels.as_ptr(),
                    length,
                    &raw mut written,
                    ptr::null_mut(),
                )
            } == 0
                || written != length
            {
                return Err("dump write".into());
            }
            Ok(())
        }
    }
    impl Drop for Dump {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Dump owns its optional file handle exactly once.
                unsafe {
                    windows_sys::Win32::Foundation::CloseHandle(self.0);
                }
            }
        }
    }
    fn quad(rect: [f32; 4], color: [f32; 4], mask: bool) -> Instance {
        Instance {
            rect,
            color,
            uv: if mask {
                [0.0, 0.0, 0.02, 0.02]
            } else {
                [0.5 / ATLAS_SIZE as f32; 4]
            },
        }
    }
    fn frame(step: u32) -> Vec<Instance> {
        let mut items = vec![quad([-1.0, 1.0, 1.0, -1.0], [0.16, 0.17, 0.2, 1.0], false)];
        for row in 0..12 {
            let y = 0.95 - row as f32 * 0.16;
            for col in 0..8 {
                let x = -1.02 + col as f32 * 0.25;
                items.push(quad(
                    [x, y + 0.06, x + 0.28, y - 0.19],
                    [0.015 * col as f32, 0.3, 0.2, 0.6],
                    true,
                ));
            }
        }
        // Local motion, nonlocal erasure, overhang and order changes.
        let band = step % 12;
        let index = (band * 8 + 1) as usize;
        items[index].rect[0] += (step % 3) as f32 * 0.01;
        items[index].uv[0] += 0.001;
        if step.is_multiple_of(7) {
            items.remove(index);
        }
        if step.is_multiple_of(11) {
            items.swap(2, 90);
        }
        if step == 19 {
            items.push(quad([-1.0, 1.0e20, 1.0, 0.1], [0.2, 0.0, 0.0, 0.5], false));
        }
        items.push(Instance {
            rect: [0.6, 0.4, 0.99, 0.1],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [0.0, 0.0, 0.0, -1.0],
        });
        items
    }
    fn pump() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
        };
        // SAFETY: Dispatch only this probe thread's messages to live system procedures.
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&raw mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        }
    }
    pub fn run() -> Result<(), String> {
        let dump = Dump::open()?;
        let window = window()?;
        let mut retained = d3d(Renderer::new(Some(window.0), 256, 256, true))?;
        retained.sync_interval = 0;
        let mut reference = d3d(Renderer::new(None, 256, 256, true))?;
        let mut atlas = vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        for (index, value) in atlas.iter_mut().enumerate() {
            *value = if index % 3 == 0 { 255 } else { 79 };
        }
        let colors = [70, 90, 100, 255].repeat(256 * 256);
        for step in 0..200 {
            pump();
            if step == 110 || step == 128 {
                let size = if step == 110 { (257, 211) } else { (256, 256) };
                d3d(retained.resize(size.0, size.1))?;
                d3d(reference.resize(size.0, size.1))?;
                // Resize can be painted before the caller submits new geometry.
                d3d(reference.configure(&atlas, &colors, &frame(step - 1)))?;
                d3d(retained.paint())?;
                d3d(reference.paint())?;
                if d3d(retained.bitmap())? != d3d(reference.bitmap())? {
                    return Err(format!("resize-without-upload mismatch at {step}"));
                }
            }
            let instances = frame(step);
            if step % 31 == 0 {
                atlas[25] ^= 255;
                d3d(retained.configure(&atlas, &colors, &instances))?;
            } else {
                d3d(retained.update_instances(&instances))?;
            }
            // configure invalidates retained damage, giving a forced full redraw.
            d3d(reference.configure(&atlas, &colors, &instances))?;
            if step == 72 {
                retained.inject_after.set(Some(0));
            }
            d3d(retained.paint())?;
            d3d(reference.paint())?;
            let expected = d3d(reference.bitmap())?;
            for repeat in 0..(1 + step % 3) {
                let actual = d3d(retained.bitmap())?;
                if actual != expected {
                    return Err(format!("pixel mismatch step {step}, repeat {repeat}"));
                }
                if repeat == 0 {
                    dump.write(&actual)?;
                }
                // Odd and even numbers of Presents must preserve the history.
                d3d(retained.paint())?;
            }
        }
        // Every readback above reused a staging texture made by an earlier
        // capture, resize (step 110/128) or recreated device (step 72). A
        // renderer's very first capture of the same scene must agree.
        let mut first = d3d(Renderer::new(None, 256, 256, true))?;
        d3d(first.configure(&atlas, &colors, &frame(199)))?;
        d3d(first.paint())?;
        if d3d(first.bitmap())? != d3d(reference.bitmap())? {
            return Err("first readback differs from reused staging".into());
        }
        // A -> B -> repeated Present -> A must repaint the old scene, rather
        // than accidentally comparing A with keys retained from before B.
        for repeats in 0..5 {
            for step in [0, 1, 0] {
                let instances = frame(step);
                d3d(retained.update_instances(&instances))?;
                d3d(reference.configure(&atlas, &colors, &instances))?;
                d3d(retained.paint())?;
                d3d(reference.paint())?;
                for _ in 0..repeats {
                    d3d(retained.paint())?;
                }
                if d3d(retained.bitmap())? != d3d(reference.bitmap())? {
                    return Err(format!(
                        "reverted scene mismatch, repeats {repeats}, step {step}"
                    ));
                }
            }
        }
        Ok(())
    }
}
