use alloc::{boxed::Box, vec, vec::Vec};
use core::{
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicUsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, HWND, WAIT_OBJECT_0},
    Storage::FileSystem::{ReadFile, WriteFile},
    System::{
        Console::COORD,
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        Pipes::CreatePipe,
        SystemInformation::GetTickCount64,
        Threading::{
            CreateProcessW, CreateThread, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
            InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            PROCESS_INFORMATION, STARTUPINFOEXW, Sleep, TerminateProcess,
            UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
    UI::WindowsAndMessaging::PostMessageW,
};
use windows_sys::core::w;

// One burst fits in 64 KiB. Backpressure preserves bytes once the ring is full.
const CAP: usize = 65536;
const WAKE: u32 = 0x8001;
type Create = unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut isize) -> i32;
type Resize = unsafe extern "system" fn(isize, COORD) -> i32;
// Microsoft conpty-static.h: HRESULT WINAPI (HPCON, BOOL).
type Clear = unsafe extern "system" fn(isize, i32) -> i32;
type Close = unsafe extern "system" fn(isize);
// Microsoft conpty.dll (winconpty.h): HRESULT WINAPI (HPCON), (HPCON, BOOL),
// (HPCON, HWND). The system kernel32 provider exports none of them.
type Release = unsafe extern "system" fn(isize) -> i32;
type ShowHide = unsafe extern "system" fn(isize, i32) -> i32;
type Reparent = unsafe extern "system" fn(isize, HWND) -> i32;
#[derive(Debug)]
struct Api {
    scraper: bool,
    /// A console received from Windows' default-terminal handoff (ADR 0014):
    /// `OpenConsole` hosts it, so it behaves like the bundled provider.
    adopted: bool,
    create: Create,
    resize: Resize,
    close: Close,
    clear: Option<Clear>,
    /// Lets `OpenConsole` exit once its last program has (after the child
    /// starts), instead of when the console is closed.
    release: Option<Release>,
    /// Tells `OpenConsole` whether the terminal window is shown, so
    /// `IsIconic(GetConsoleWindow())` and `ShowWindow` on it agree.
    show_hide: Option<ShowHide>,
    /// Makes the terminal window the owner of `GetConsoleWindow()`.
    reparent: Option<Reparent>,
    module: Option<Module>,
}
/// Resolve one optional export.
/// # Safety
/// `T` must be the export's `extern "system"` function pointer type.
unsafe fn export<T: Copy>(
    module: windows_sys::Win32::Foundation::HMODULE,
    name: &core::ffi::CStr,
) -> Option<T> {
    const { assert!(core::mem::size_of::<T>() == core::mem::size_of::<usize>()) };
    // SAFETY: The caller names the export's real signature; GetProcAddress
    // only reads the terminated name.
    unsafe {
        let address = GetProcAddress(module, name.as_ptr().cast())?;
        Some(core::mem::transmute_copy::<
            unsafe extern "system" fn() -> isize,
            T,
        >(&address))
    }
}
impl Api {
    fn load() -> Option<Self> {
        // SAFETY: kernel32 lives for the process lifetime.
        unsafe { Self::from_module(GetModuleHandleW(w!("kernel32.dll")), false) }
    }
    unsafe fn from_module(
        module: windows_sys::Win32::Foundation::HMODULE,
        sidecar: bool,
    ) -> Option<Self> {
        // SAFETY: kernel32 is loaded for the process lifetime. Signatures match Win32.
        unsafe {
            Some(Self {
                module: None,
                scraper: false,
                adopted: false,
                release: sidecar
                    .then(|| export::<Release>(module, c"ConptyReleasePseudoConsole"))
                    .flatten(),
                show_hide: sidecar
                    .then(|| export::<ShowHide>(module, c"ConptyShowHidePseudoConsole"))
                    .flatten(),
                reparent: sidecar
                    .then(|| export::<Reparent>(module, c"ConptyReparentPseudoConsole"))
                    .flatten(),
                clear: GetProcAddress(
                    module,
                    if sidecar {
                        c"ConptyClearPseudoConsole"
                    } else {
                        c"ClearPseudoConsole"
                    }
                    .as_ptr()
                    .cast(),
                )
                .or_else(|| {
                    sidecar
                        .then(|| GetProcAddress(module, c"ClearPseudoConsole".as_ptr().cast()))
                        .flatten()
                })
                .map(|address| {
                    core::mem::transmute::<unsafe extern "system" fn() -> isize, Clear>(address)
                }),
                create: core::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(
                    GetProcAddress(
                        module,
                        if sidecar {
                            c"ConptyCreatePseudoConsole"
                        } else {
                            c"CreatePseudoConsole"
                        }
                        .as_ptr()
                        .cast(),
                    )?,
                ),
                resize: core::mem::transmute::<unsafe extern "system" fn() -> isize, Resize>(
                    GetProcAddress(
                        module,
                        if sidecar {
                            c"ConptyResizePseudoConsole"
                        } else {
                            c"ResizePseudoConsole"
                        }
                        .as_ptr()
                        .cast(),
                    )?,
                ),
                close: core::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(
                    GetProcAddress(
                        module,
                        if sidecar {
                            c"ConptyClosePseudoConsole"
                        } else {
                            c"ClosePseudoConsole"
                        }
                        .as_ptr()
                        .cast(),
                    )?,
                ),
            })
        }
    }
}
#[derive(Debug)]
struct Module(windows_sys::Win32::Foundation::HMODULE);
impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: All consoles have closed before the owning API is dropped.
        unsafe {
            windows_sys::Win32::Foundation::FreeLibrary(self.0);
        }
    }
}
#[derive(Debug)]
pub(super) struct Handle(pub(super) HANDLE);
impl Default for Handle {
    fn default() -> Self {
        Self(ptr::null_mut())
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: This wrapper uniquely owns the handle.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
pub(super) fn pipe() -> Result<(Handle, Handle), u32> {
    let (mut read, mut write) = (Handle::default(), Handle::default());
    // SAFETY: Writable handle outputs, non-inheritable synchronous pipe.
    unsafe {
        if CreatePipe(&raw mut read.0, &raw mut write.0, ptr::null(), 65536) == 0 {
            return Err(GetLastError());
        }
    }
    Ok((read, write))
}
#[derive(Debug)]
struct Shared {
    scraper: bool,
    barrier: AtomicU8,
    bytes: Box<[AtomicU8]>,
    read: AtomicUsize,
    write: AtomicUsize,
    stop: AtomicBool,
    pending: AtomicBool,
    done: AtomicBool,
    process: AtomicUsize,
    output: Handle,
    /// The window that drains this console; a tab moved to another window
    /// moves it (`ConPty::set_window`).
    window: AtomicPtr<core::ffi::c_void>,
}
impl Shared {
    // Boxed: the reader and waiter threads hold its address.
    #[allow(clippy::unnecessary_box_returns)]
    fn new(scraper: bool, output: Handle, window: HWND) -> Box<Self> {
        Box::new(Self {
            scraper,
            barrier: AtomicU8::new(0),
            bytes: (0..CAP).map(|_| AtomicU8::new(0)).collect(),
            read: AtomicUsize::new(0),
            write: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
            pending: AtomicBool::new(false),
            done: AtomicBool::new(false),
            process: AtomicUsize::new(0),
            output,
            window: AtomicPtr::new(window),
        })
    }
    /// What a dropped `ConPty` keeps once its teardown owns the real one.
    #[allow(clippy::unnecessary_box_returns)]
    fn empty() -> Box<Self> {
        Box::new(Self {
            scraper: false,
            barrier: AtomicU8::new(0),
            bytes: Box::default(),
            read: AtomicUsize::new(0),
            write: AtomicUsize::new(0),
            stop: AtomicBool::new(true),
            pending: AtomicBool::new(false),
            done: AtomicBool::new(true),
            process: AtomicUsize::new(0),
            output: Handle::default(),
            window: AtomicPtr::new(ptr::null_mut()),
        })
    }
    fn wake(&self) {
        let window = self.window.load(Ordering::Acquire);
        if !self.pending.swap(true, Ordering::AcqRel) && !window.is_null() {
            // SAFETY: Posting does not dereference the HWND and carries no borrowed data.
            unsafe {
                PostMessageW(window, WAKE, 0, 0);
            }
        }
    }
}
/// Inspector facts about the selected provider and child. System `ConPTY` loads no
/// conpty.dll or OpenConsole.exe, so its module fields stay empty.
#[allow(clippy::struct_excessive_bools)] // Independent provider and compatibility facts.
#[derive(Debug)]
pub struct Report {
    pub scraper: bool,
    pub bundled: bool,
    pub clear: bool,
    pub module: alloc::string::String,
    pub module_version: alloc::string::String,
    pub companion: alloc::string::String,
    pub companion_version: alloc::string::String,
    pub flags: u32,
    pub command: alloc::string::String,
    pub pid: u32,
    pub legacy_colors: bool,
    pub rewrites: u64,
}
/// Owns the child, pipes, pseudoconsole and reader thread. Drop joins before freeing buffers.
#[derive(Debug)]
pub struct ConPty {
    legacy_colors: bool,
    flags: u32,
    command: alloc::string::String,
    colors: crate::legacy_colors::LegacyColors,
    /// Inbox conhost filters: `OSC 133` arrives out of frame order and cell widths
    /// differ; see `inbox_prompt_marks` and `inbox_widths`.
    inbox: Option<crate::inbox_output::InboxOutput>,
    queued: [u8; crate::inbox_output::InboxOutput::MAX_OUTPUT],
    queued_count: usize,
    queued_read: usize,
    api: Api,
    console: isize,
    /// The window state last told to the console (`ConptyShowHidePseudoConsole`).
    visible: Option<bool>,
    job: Handle,
    input: Handle,
    child: Handle,
    reader: Handle,
    waiter: Handle,
    shared: Box<Shared>,
    input_trace: Option<v7_platform_windows::Trace>,
    #[cfg(feature = "experiment")]
    output_trace: Option<v7_platform_windows::Trace>,
}
impl ConPty {
    #[must_use]
    pub fn inspector(&self) -> Report {
        // SAFETY: The child and optional library are owned and live here.
        let pid = unsafe { windows_sys::Win32::System::Threading::GetProcessId(self.child.0) };
        let mut report = Report {
            scraper: self.is_scraper(),
            bundled: self.modern(),
            clear: self.api.clear.is_some(),
            module: alloc::string::String::new(),
            module_version: alloc::string::String::new(),
            companion: alloc::string::String::new(),
            companion_version: alloc::string::String::new(),
            flags: self.flags,
            command: self.command.clone(),
            pid,
            legacy_colors: self.legacy_colors,
            rewrites: self.colors.rewrites,
        };
        let Some(module) = self.api.module.as_ref() else {
            return report;
        };
        let mut path = vec![0_u16; 32768];
        // SAFETY: The loaded module is owned; the output buffer length is passed.
        let n = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
                module.0,
                path.as_mut_ptr(),
                32768,
            )
        };
        report.module = alloc::string::String::from_utf16_lossy(
            path.get(..usize::try_from(n).unwrap_or(0))
                .unwrap_or_default(),
        );
        report.companion = report
            .module
            .rsplit_once('\\')
            .map_or_else(alloc::string::String::new, |(dir, _)| {
                alloc::format!("{dir}\\OpenConsole.exe")
            });
        report.module_version = v7_platform_windows::file_version(&report.module);
        report.companion_version = v7_platform_windows::file_version(&report.companion);
        report
    }
    #[must_use]
    pub fn is_inbox(&self) -> bool {
        !self.modern() && !self.api.scraper
    }
    /// Microsoft's newer `OpenConsole` hosts this console: the bundled sidecar
    /// or a default-terminal handoff.
    fn modern(&self) -> bool {
        self.api.module.is_some() || self.api.adopted
    }
    /// Take over a console Windows handed to Voyager7 as its default terminal.
    /// The handles become this Backend's; the console is resized to the grid.
    /// # Errors
    /// Returns invalid handles, thread creation or resize failures.
    #[inline(never)] // Rare path: one copy, not one per surface-creation site.
    pub fn adopt(
        handoff: &v7_core::default_terminal::Handoff,
        cols: u16,
        rows: u16,
        window: HWND,
    ) -> Result<Self, u32> {
        let handle = |value: u64| Handle(value as HANDLE);
        let (input, output) = (handle(handoff.input), handle(handoff.output));
        let child = client(handle(handoff.client));
        let command = image_name(&child);
        let console = Box::into_raw(Box::new(Adopted {
            signal: handle(handoff.signal),
            reference: handle(handoff.reference),
            _server: handle(handoff.server),
        })) as isize;
        let mut backend = Self {
            legacy_colors: true,
            flags: 0,
            command,
            colors: crate::legacy_colors::LegacyColors::default(),
            inbox: None,
            queued: [0; crate::inbox_output::InboxOutput::MAX_OUTPUT],
            queued_count: 0,
            queued_read: 0,
            api: Api {
                scraper: false,
                adopted: true,
                create: scraper_create,
                resize: adopted_resize,
                close: adopted_close,
                clear: Some(adopted_clear),
                release: Some(adopted_release),
                show_hide: Some(adopted_show_hide),
                reparent: Some(adopted_reparent),
                module: None,
            },
            console,
            visible: None,
            input_trace: v7_platform_windows::Trace::argument("--diag-input")?,
            #[cfg(feature = "experiment")]
            output_trace: None,
            job: Handle::default(),
            input,
            child: Handle::default(),
            reader: Handle::default(),
            waiter: Handle::default(),
            shared: Shared::new(false, output, window),
        };
        backend.start_reader()?;
        backend.child = child;
        backend.watch_child()?;
        backend.resize(cols, rows)?;
        backend.follow_window(window);
        backend.release();
        Ok(backend)
    }
    /// Take over a console agent the default-terminal hook started (ADR
    /// 0015): duplicate its pipe ends out of it, signal it, and run it as a
    /// Win7 tab whose child is the agent.
    /// # Errors
    /// Returns open, duplication, thread creation or resize failures.
    #[inline(never)] // Rare path: one copy, not one per surface-creation site.
    pub fn adopt_agent(
        agent: &v7_core::default_terminal::Agent,
        cols: u16,
        rows: u16,
        window: HWND,
    ) -> Result<Self, u32> {
        let (process, input, output) = crate::scraper_defterm::take(agent)?;
        let mut backend = Self {
            legacy_colors: false,
            flags: 0,
            command: image_name(&process),
            colors: crate::legacy_colors::LegacyColors::default(),
            inbox: None,
            queued: [0; crate::inbox_output::InboxOutput::MAX_OUTPUT],
            queued_count: 0,
            queued_read: 0,
            api: scraper_api(),
            console: 0,
            visible: None,
            input_trace: v7_platform_windows::Trace::argument("--diag-input")?,
            #[cfg(feature = "experiment")]
            output_trace: None,
            job: Handle::default(),
            input,
            child: Handle::default(),
            reader: Handle::default(),
            waiter: Handle::default(),
            shared: Shared::new(true, output, window),
        };
        backend.start_reader()?;
        backend.child = process;
        backend.watch_child()?;
        backend.resize(cols, rows)?;
        Ok(backend)
    }
    #[must_use]
    pub fn is_scraper(&self) -> bool {
        self.api.scraper
    }
    /// The process this console started and how deep the shell sits under
    /// it: the shell itself (0) under `ConPTY`, the Windows 7 agent whose
    /// child is the shell (1) under the Scraper. None for a console handed
    /// over, whose program Voyager7 did not start.
    #[must_use]
    pub fn process(&self) -> Option<(u32, u32)> {
        if self.child.0.is_null() {
            return None;
        }
        // SAFETY: The child handle is owned and live.
        let pid = unsafe { windows_sys::Win32::System::Threading::GetProcessId(self.child.0) };
        (pid != 0).then_some((pid, u32::from(self.api.scraper)))
    }
    #[must_use]
    pub fn available() -> bool {
        Api::load().is_some()
    }
    /// # Errors
    /// Returns a Win32 error or unavailable (50).
    pub fn start(command: &str, cols: u16, rows: u16, window: HWND) -> Result<Self, u32> {
        Self::start_with_flags(command, cols, rows, window, 0)
    }
    /// Diagnostic constructor for testing undocumented inbox-ConPTY flags.
    /// # Errors
    /// Returns startup errors; successful creation alone does not prove flag support.
    pub fn start_with_flags(
        command: &str,
        cols: u16,
        rows: u16,
        window: HWND,
        flags: u32,
    ) -> Result<Self, u32> {
        #[cfg(feature = "experiment")]
        if let Some(path) = v7_platform_windows::arguments()
            .windows(2)
            .find(|a| a.first().is_some_and(|v| v == "--conpty-library"))
            .and_then(|a| a.get(1))
        {
            return Self::start_with_library(command, cols, rows, window, flags, path);
        }
        Self::start_selected(command, cols, rows, window, flags, Preference::Auto)
    }
    /// Start with the configured provider, falling back on every sidecar startup error.
    /// # Errors
    /// Returns the system provider's startup error if neither provider starts.
    pub fn start_selected(
        command: &str,
        cols: u16,
        rows: u16,
        window: HWND,
        flags: u32,
        preference: Preference,
    ) -> Result<Self, u32> {
        Self::start_configured(command, cols, rows, window, flags, preference, true)
    }

    /// Start a backend with the Win7 hook's VT policy: `win7_vt` true takes
    /// VT ownership implicitly, false is scraper-only (never VT ownership).
    ///
    /// # Errors
    /// Returns a backend startup error if no selected provider starts.
    pub fn start_configured(
        command: &str,
        cols: u16,
        rows: u16,
        window: HWND,
        flags: u32,
        preference: Preference,
        win7_vt: bool,
    ) -> Result<Self, u32> {
        if preference == Preference::Scraper || !Self::available() {
            return Self::start_api(command, cols, rows, window, flags, scraper_api(), win7_vt);
        }
        if preference != Preference::System {
            match bundled_api().and_then(|api| {
                Self::start_api(
                    command,
                    cols,
                    rows,
                    window,
                    crate::bundled_flags(flags),
                    api,
                    false,
                )
            }) {
                Ok(backend) => {
                    v7_platform_windows::debug("ConPTY: bundled Microsoft 1.25.260930003\n");
                    return Ok(backend);
                }
                Err(error) => v7_platform_windows::debug(&alloc::format!(
                    "ConPTY: bundled unavailable/startup failed ({error:#x}); falling back to system\n"
                )),
            }
        }
        let backend = Self::start_api(
            command,
            cols,
            rows,
            window,
            flags,
            Api::load().ok_or(50_u32)?,
            false,
        )?;
        v7_platform_windows::debug("ConPTY: system kernel32 (inbox)\n");
        Ok(backend)
    }
    /// Explicit-path diagnostics use the same module owner and startup path.
    /// # Errors
    /// Returns loader, export resolution or child startup errors.
    #[cfg(feature = "experiment")]
    pub fn start_with_library(
        command: &str,
        cols: u16,
        rows: u16,
        window: HWND,
        flags: u32,
        path: &str,
    ) -> Result<Self, u32> {
        Self::start_api(
            command,
            cols,
            rows,
            window,
            flags,
            load_library(&path.encode_utf16().chain(Some(0)).collect::<Vec<_>>())?,
            false,
        )
    }
    fn start_api(
        command: &str,
        cols: u16,
        rows: u16,
        window: HWND,
        flags: u32,
        api: Api,
        win7_vt: bool,
    ) -> Result<Self, u32> {
        let input_trace = v7_platform_windows::Trace::argument("--diag-input")?;
        #[cfg(feature = "experiment")]
        let output_trace = v7_platform_windows::Trace::argument("--diag-output")?;
        let (input_read, input) = pipe()?;
        let (output, output_write) = pipe()?;
        let mut console = 0;
        let size = size(cols, rows)?;
        // SAFETY: Pipes remain live until child startup completes; console is writable.
        let result =
            unsafe { (api.create)(size, input_read.0, output_write.0, flags, &raw mut console) };
        if result < 0 {
            return Err(result.cast_unsigned());
        }
        let scraper = api.scraper;
        let mut backend = Self {
            legacy_colors: api.module.is_some(),
            flags,
            command: command.into(),
            colors: crate::legacy_colors::LegacyColors::default(),
            inbox: (api.module.is_none() && !api.scraper).then(|| {
                crate::inbox_output::InboxOutput::new(
                    os_version()
                        .is_ok_and(|(_, _, build)| build < 22000)
                        .then(|| crate::inbox_widths::InboxWidths::new(v7_vt::codepoint_width)),
                )
            }),
            queued: [0; crate::inbox_output::InboxOutput::MAX_OUTPUT],
            queued_count: 0,
            queued_read: 0,
            api,
            console,
            visible: None,
            input_trace,
            #[cfg(feature = "experiment")]
            output_trace,
            job: Handle::default(),
            input,
            child: Handle::default(),
            reader: Handle::default(),
            waiter: Handle::default(),
            shared: Shared::new(scraper, output, window),
        };
        backend.start_reader()?;
        // Before the program connects, as `OpenConsole` expects (GH#12515).
        backend.follow_window(window);
        let child = if backend.api.scraper {
            crate::scraper::spawn(command, cols, rows, input_read.0, output_write.0, win7_vt).map(
                |(child, job)| {
                    backend.job = job;
                    child
                },
            )
        } else {
            spawn(command, console)
        };
        drop(input_read);
        drop(output_write);
        backend.child = child?;
        // The program holds its own reference to the console now.
        backend.release();
        backend.watch_child()?;
        Ok(backend)
    }
    /// Let the console host exit after its last program instead of when the
    /// tab closes (`ConptyReleasePseudoConsole`): the output pipe then ends
    /// once everything `OpenConsole` drew has been read.
    fn release(&mut self) {
        if let Some(release) = self.api.release
            && self.console != 0
        {
            // SAFETY: Resolved from this console's module; the console is live.
            unsafe {
                release(self.console);
            }
        }
    }
    /// Make `window` the owner of `GetConsoleWindow()`, so dialogs a program
    /// opens over its console window open over Voyager7's, and send it the
    /// window's state.
    fn follow_window(&mut self, window: HWND) {
        if self.console == 0 || window.is_null() {
            return;
        }
        if let Some(reparent) = self.api.reparent {
            // SAFETY: Resolved from this console's module; the console is live.
            unsafe {
                reparent(self.console, window);
            }
        }
        self.visible = None;
        self.sync_visibility();
    }
    /// Keep `OpenConsole`'s window state (`IsIconic(GetConsoleWindow())`)
    /// that of the terminal window. Checked as output drains: two cheap
    /// window-state reads, a signal only on change.
    fn sync_visibility(&mut self) {
        let Some(show_hide) = self.api.show_hide else {
            return;
        };
        let window = self.shared.window.load(Ordering::Acquire);
        if window.is_null() || self.console == 0 {
            return;
        }
        // SAFETY: Window-state queries validate the handle.
        let shown = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(window) != 0
                && windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(window) == 0
        };
        if self.visible != Some(shown) {
            self.visible = Some(shown);
            // SAFETY: Resolved from this console's module; the console is live.
            unsafe {
                show_hide(self.console, i32::from(shown));
            }
        }
    }
    fn start_reader(&mut self) -> Result<(), u32> {
        // SAFETY: Shared stays at this boxed address until the reader joins in Drop.
        unsafe {
            self.reader.0 = CreateThread(
                ptr::null(),
                0,
                Some(reader),
                ptr::from_ref(self.shared.as_ref()).cast_mut().cast(),
                0,
                ptr::null_mut(),
            );
        }
        if self.reader.0.is_null() {
            return Err(8);
        }
        Ok(())
    }
    fn watch_child(&mut self) -> Result<(), u32> {
        self.shared
            .process
            .store(self.child.0 as usize, Ordering::Release);
        // SAFETY: Shared and its process handle remain live until both threads join.
        unsafe {
            self.waiter.0 = CreateThread(
                ptr::null(),
                0,
                Some(waiter),
                ptr::from_ref(self.shared.as_ref()).cast_mut().cast(),
                0,
                ptr::null_mut(),
            );
        }
        if self.waiter.0.is_null() {
            return Err(8);
        }
        Ok(())
    }
    /// # Errors
    /// Returns a Win32 error for a broken input channel.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), u32> {
        if self.api.scraper {
            if !bytes.is_empty() {
                v7_platform_windows::desktop::trace_mark(1);
            }
            let result = crate::scraper::send(self.input.0, 0, bytes);
            if !bytes.is_empty() {
                v7_platform_windows::desktop::trace_mark(2);
            }
            return result;
        }
        if let Some(trace) = &mut self.input_trace {
            trace.record(bytes)?;
        }
        if !bytes.is_empty() {
            v7_platform_windows::desktop::trace_mark(1);
        }
        for chunk in bytes.chunks(4096) {
            let mut count = 0;
            // SAFETY: Borrowed input lives through synchronous WriteFile.
            unsafe {
                if WriteFile(
                    self.input.0,
                    chunk.as_ptr(),
                    u32::try_from(chunk.len()).map_err(|_| 87_u32)?,
                    &raw mut count,
                    ptr::null_mut(),
                ) == 0
                {
                    return Err(GetLastError());
                }
            }
            if usize::try_from(count).ok() != Some(chunk.len()) {
                return Err(29);
            }
        }
        if !bytes.is_empty() {
            v7_platform_windows::desktop::trace_mark(2);
        }
        Ok(())
    }
    /// Consume the previous geometry and report whether the viewport can reflow.
    /// # Errors
    /// Returns a broken channel or timeout if the agent cannot reach the barrier.
    pub fn resize_barrier(&mut self, mut consume: impl FnMut(&[u8])) -> Result<bool, u32> {
        self.barrier(2, &[0], &mut consume)
    }
    /// Save a real-console snapshot while stopping at the same stream barrier.
    /// # Errors
    /// Returns transport, file, or timeout errors.
    pub fn snapshot_barrier(
        &mut self,
        path: &str,
        mut consume: impl FnMut(&[u8]),
    ) -> Result<(), u32> {
        self.barrier(3, path.as_bytes(), &mut consume).map(|_| ())
    }
    fn barrier(
        &mut self,
        kind: u8,
        payload: &[u8],
        consume: &mut impl FnMut(&[u8]),
    ) -> Result<bool, u32> {
        if !self.is_scraper() {
            return Ok(true);
        }
        self.shared.barrier.store(0, Ordering::Release);
        crate::scraper::send(self.input.0, kind, payload)?;
        let mut bytes = [0; 8192];
        for _ in 0..3000 {
            let count = self.drain(&mut bytes);
            consume(bytes.get(..count).ok_or(87_u32)?);
            let acknowledgement = self.shared.barrier.load(Ordering::Acquire);
            if acknowledgement != 0
                && count == 0
                && self.shared.read.load(Ordering::Acquire)
                    == self.shared.write.load(Ordering::Acquire)
            {
                return Ok(acknowledgement == crate::scraper::VT_PAUSED);
            }
            if self.finished() {
                return Err(109);
            }
            // SAFETY: Bounded wait while draining prevents pipe backpressure deadlock.
            unsafe {
                Sleep(1);
            }
        }
        Err(1460)
    }
    /// Configure the compatibility policy before the first drain.
    pub fn set_legacy_default_colors(&mut self, enabled: bool) {
        self.legacy_colors = enabled && self.modern();
    }
    /// Drain at most the caller's capacity. Acknowledge the wake once per UI tick.
    pub fn drain(&mut self, output: &mut [u8]) -> usize {
        self.sync_visibility();
        let mut read = self.shared.read.load(Ordering::Relaxed);
        let finished = self.finished();
        let write = self.shared.write.load(Ordering::Acquire);
        let mut count = 0;
        // Each iteration emits a byte or consumes one of the bounded ring's bytes.
        for _ in 0..CAP + output.len() {
            if count == output.len() {
                break;
            }
            if self.queued_read < self.queued_count {
                if let Some(target) = output.get_mut(count) {
                    *target = self.queued.get(self.queued_read).copied().unwrap_or(0);
                }
                self.queued_read += 1;
                count += 1;
            } else if read != write {
                let byte = self
                    .shared
                    .bytes
                    .get(read % CAP)
                    .map_or(0, |b| b.load(Ordering::Relaxed));
                read = read.wrapping_add(1);
                self.queued_read = 0;
                self.queued_count = if self.legacy_colors {
                    self.colors.push(byte, colors_out(&mut self.queued))
                } else if let Some(inbox) = &mut self.inbox {
                    inbox.push(byte, &mut self.queued)
                } else {
                    *self.queued.first_mut().unwrap_or_else(|| unreachable!()) = byte;
                    1
                };
            } else {
                self.queued_read = 0;
                self.queued_count = if !finished {
                    0
                } else if let Some(inbox) = &mut self.inbox {
                    inbox.finish(&mut self.queued)
                } else {
                    self.colors.finish(colors_out(&mut self.queued))
                };
                if self.queued_count == 0 {
                    break;
                }
            }
        }
        if count != 0 {
            v7_platform_windows::desktop::trace_mark(5);
        }
        #[cfg(feature = "experiment")]
        if let Some(trace) = &mut self.output_trace {
            let _ = trace.record(output.get(..count).unwrap_or_default());
        }
        self.shared.read.store(read, Ordering::Release);
        count
    }
    /// Wake `window` from now on, as when this console's tab moves to a new
    /// window. A wake already posted to the old window is posted again, so
    /// output that arrived during the move is drained by the new one.
    pub fn set_window(&mut self, window: HWND) {
        self.shared.window.store(window, Ordering::Release);
        self.shared.pending.store(false, Ordering::Release);
        self.shared.wake();
        self.follow_window(window);
    }
    /// Acknowledge a delivered UI wake after the whole bounded batch has drained.
    pub fn rearm(&mut self) {
        self.shared.pending.store(false, Ordering::Release);
        if self.queued_read < self.queued_count
            || self.shared.write.load(Ordering::Acquire) != self.shared.read.load(Ordering::Acquire)
        {
            self.shared.wake();
        }
    }
    /// # Errors
    /// Returns invalid dimensions or a `ConPTY` failure.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), u32> {
        let size = size(cols, rows)?;
        if self.api.scraper {
            let [a, b] = cols.to_le_bytes();
            let [c, d] = rows.to_le_bytes();
            return crate::scraper::send(self.input.0, 1, &[a, b, c, d]);
        }
        // SAFETY: Sole live pseudoconsole handle; dimensions are positive.
        let result = unsafe { (self.api.resize)(self.console, size) };
        if result < 0 {
            return Err(result.cast_unsigned());
        }
        Ok(())
    }
    /// Ask the active provider to clear its buffer. The caller must match the local screen.
    /// `keep_cursor_row` retains the prompt and column, moving its row to the top.
    /// Returns false without side effects when the export is absent.
    /// # Errors
    /// Returns the provider's HRESULT if the request cannot be sent.
    pub fn clear(&mut self, keep_cursor_row: bool) -> Result<bool, u32> {
        let Some(clear) = self.api.clear else {
            return Ok(false);
        };
        // SAFETY: Resolved from this console's owning module, retained until Drop.
        let result = unsafe { clear(self.console, i32::from(keep_cursor_row)) };
        if result < 0 {
            return Err(result.cast_unsigned());
        }
        Ok(true)
    }
    #[must_use]
    pub fn exit_code(&self) -> Option<u32> {
        // SAFETY: Child handle is live; code output is writable.
        unsafe {
            if WaitForSingleObject(self.child.0, 0) != WAIT_OBJECT_0 {
                return None;
            }
            let mut code = 0;
            if GetExitCodeProcess(self.child.0, &raw mut code) == 0 {
                return None;
            }
            Some(code)
        }
    }
    /// Windows 10's inbox conhost fail-fast (`STATUS_STACK_BUFFER_OVERRUN`)
    /// took the console down: ADR 0012, microsoft/terminal#1856. Asked once
    /// the child has exited. On every normal exit inbox conhost is still
    /// running then (it waits for `ClosePseudoConsole`), so only a host that
    /// died first, with this status, answers true.
    #[must_use]
    pub fn host_crashed(&self) -> bool {
        if !self.is_inbox() || self.console == 0 {
            return false;
        }
        // The kernel32 HPCON points at { signal, reference, host process }
        // handles (winconpty's PseudoConsole, the same code as kernelbase).
        // Undocumented, so only a handle that reports this exit code counts;
        // a different layout reads a non-process handle and answers false.
        let mut code = 0;
        // SAFETY: The console is live until Drop and its record holds at
        // least these three handles; GetExitCodeProcess only queries.
        unsafe {
            let host = *(self.console as *const HANDLE).add(2);
            GetExitCodeProcess(host, &raw mut code) != 0 && code == 0xC000_0409
        }
    }
    #[must_use]
    pub fn finished(&self) -> bool {
        self.shared.done.load(Ordering::Acquire)
    }
}
/// Closes the tab instantly: the program is asked to end and given time on
/// a thread of its own (`Teardown`).
impl Drop for ConPty {
    fn drop(&mut self) {
        // No wake reaches the window any more, and output is discarded.
        self.shared.window.store(ptr::null_mut(), Ordering::Release);
        self.shared.stop.store(true, Ordering::Release);
        Teardown {
            api: core::mem::replace(&mut self.api, scraper_api()),
            console: core::mem::take(&mut self.console),
            job: core::mem::take(&mut self.job),
            input: core::mem::take(&mut self.input),
            child: core::mem::take(&mut self.child),
            reader: core::mem::take(&mut self.reader),
            waiter: core::mem::take(&mut self.waiter),
            _shared: core::mem::replace(&mut self.shared, Shared::empty()),
        }
        .start();
    }
}
/// What a closed `ConPty` hands to its teardown thread.
struct Teardown {
    api: Api,
    console: isize,
    job: Handle,
    input: Handle,
    child: Handle,
    reader: Handle,
    waiter: Handle,
    /// Freed only after both threads that read it are joined.
    _shared: Box<Shared>,
}
impl Teardown {
    fn start(self) {
        // The app's exit waits for this tab's shell (a Win7 tab's job would
        // otherwise end it with the process).
        v7_platform_windows::hold_exit();
        let context = Box::into_raw(Box::new(self));
        // SAFETY: The thread takes the boxed Teardown back exactly once.
        let thread = unsafe {
            CreateThread(
                ptr::null(),
                64 * 1024,
                Some(teardown),
                context.cast(),
                windows_sys::Win32::System::Threading::STACK_SIZE_PARAM_IS_A_RESERVATION,
                ptr::null_mut(),
            )
        };
        if thread.is_null() {
            // No thread: close here, still bounded by the grace period.
            // SAFETY: The thread was not created, so the box is still ours.
            unsafe { teardown(context.cast()) };
        } else {
            drop(Handle(thread));
        }
    }
    /// As Windows Terminal: close the console first, so its host sends
    /// `CTRL_CLOSE_EVENT` to the programs (PowerShell, bash and zsh save
    /// their history then); terminate only what outlives the grace period.
    fn run(mut self) {
        if self.api.scraper {
            // The Win7 agent sees its input end and closes its console's
            // programs itself (`scraper_close`).
            self.input = Handle::default();
        } else {
            // SAFETY: Sole owner of the console; the reader discards output,
            // so a host flushing on its way out cannot block this.
            unsafe { (self.api.close)(core::mem::take(&mut self.console)) };
            self.input = Handle::default();
        }
        let deadline = Deadline::after(crate::CLOSE_GRACE_MS);
        // SAFETY: Owned process and job handles; each call only waits or ends them.
        unsafe {
            if !self.child.0.is_null() {
                WaitForSingleObject(self.child.0, deadline.left());
            }
            if !self.job.0.is_null() {
                // Programs the shell started may still be closing.
                while job_processes(&self.job) > 0 && deadline.left() > 0 {
                    Sleep(20);
                }
                windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job.0, 1);
            }
            if !self.child.0.is_null() && WaitForSingleObject(self.child.0, 0) != WAIT_OBJECT_0 {
                TerminateProcess(self.child.0, 1);
            }
            if !self.waiter.0.is_null() {
                WaitForSingleObject(self.waiter.0, INFINITE);
            }
        }
        if !join_reader(&self.reader) {
            // A read that never returns still uses the ring and the module.
            core::mem::forget(self);
        }
    }
}
unsafe extern "system" fn teardown(context: *mut core::ffi::c_void) -> u32 {
    // SAFETY: `Teardown::start` boxed it and passes it to exactly one call.
    let teardown = unsafe { Box::from_raw(context.cast::<Teardown>()) };
    teardown.run();
    v7_platform_windows::release_exit();
    0
}
/// A bounded wait shared by several steps.
struct Deadline(u64);
impl Deadline {
    fn after(milliseconds: u32) -> Self {
        // SAFETY: The system clock is always available.
        Self(unsafe { GetTickCount64() } + u64::from(milliseconds))
    }
    fn left(&self) -> u32 {
        // SAFETY: The system clock is always available.
        let now = unsafe { GetTickCount64() };
        u32::try_from(self.0.saturating_sub(now)).unwrap_or(u32::MAX - 1)
    }
}
/// Processes still running in a tab's job.
fn job_processes(job: &Handle) -> u32 {
    use windows_sys::Win32::System::JobObjects::{
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
        QueryInformationJobObject,
    };
    // SAFETY: Plain output structure with its exact size; the job is owned.
    unsafe {
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = core::mem::zeroed();
        if QueryInformationJobObject(
            job.0,
            JobObjectBasicAccountingInformation,
            ptr::from_mut(&mut info).cast(),
            u32::try_from(core::mem::size_of_val(&info)).unwrap_or(0),
            ptr::null_mut(),
        ) == 0
        {
            return 0;
        }
        info.ActiveProcesses
    }
}
/// Join the output reader. Its pipe ends once the console host (or the Win7
/// agent) is gone; a read still blocked after that is cancelled. False when
/// it could not be joined.
fn join_reader(reader: &Handle) -> bool {
    if reader.0.is_null() {
        return true;
    }
    for _ in 0..10 {
        // SAFETY: Owned thread handle; cancelling only fails its pending read.
        unsafe {
            if WaitForSingleObject(reader.0, 500) == WAIT_OBJECT_0 {
                return true;
            }
            windows_sys::Win32::System::IO::CancelSynchronousIo(reader.0);
        }
    }
    false
}
fn size(cols: u16, rows: u16) -> Result<COORD, u32> {
    if cols == 0 || rows == 0 {
        return Err(87);
    }
    Ok(COORD {
        X: i16::try_from(cols).map_err(|_| 87_u32)?,
        Y: i16::try_from(rows).map_err(|_| 87_u32)?,
    })
}
fn spawn(command: &str, console: isize) -> Result<Handle, u32> {
    let mut command: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
    let mut length = 0;
    // SAFETY: First query only computes the required attribute storage size.
    unsafe {
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &raw mut length);
    }
    let mut storage = vec![0_usize; length.div_ceil(core::mem::size_of::<usize>())];
    let list = storage.as_mut_ptr().cast();
    // SAFETY: Storage is aligned and sized from the API query; all pointers live through CreateProcess.
    unsafe {
        if InitializeProcThreadAttributeList(list, 1, 0, &raw mut length) == 0 {
            return Err(GetLastError());
        }
        let mut info: STARTUPINFOEXW = core::mem::zeroed();
        info.StartupInfo.cb =
            u32::try_from(core::mem::size_of::<STARTUPINFOEXW>()).map_err(|_| 87_u32)?;
        info.lpAttributeList = list;
        // Explicit empty standard handles prevent inheriting a launcher's redirected pipes.
        info.StartupInfo.dwFlags = windows_sys::Win32::System::Threading::STARTF_USESTDHANDLES;
        let mut process: PROCESS_INFORMATION = core::mem::zeroed();
        let updated = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            console as *const _,
            core::mem::size_of::<isize>(),
            ptr::null_mut(),
            ptr::null(),
        ) != 0;
        let created = updated
            && CreateProcessW(
                ptr::null(),
                command.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT,
                ptr::null(),
                ptr::null(),
                &raw const info.StartupInfo,
                &raw mut process,
            ) != 0;
        let error = GetLastError();
        DeleteProcThreadAttributeList(list);
        if !created {
            return Err(error);
        }
        CloseHandle(process.hThread);
        Ok(Handle(process.hProcess))
    }
}
unsafe extern "system" fn reader(context: *mut core::ffi::c_void) -> u32 {
    // SAFETY: Start gives this thread a boxed Shared; Drop joins before freeing it.
    let shared = unsafe { &*context.cast::<Shared>() };
    let mut buffer = [0_u8; 4096];
    let mut remaining = 0_usize;
    // Intentional lifetime loop: each read and ring publication is bounded to 4096 bytes.
    loop {
        assert_eq!(shared.bytes.len(), CAP);
        if shared.scraper && remaining == 0 {
            match scraper_frame(shared.output.0) {
                Ok((kind @ (crate::scraper::NATIVE_PAUSED | crate::scraper::VT_PAUSED), 0)) => {
                    shared.barrier.store(kind, Ordering::Release);
                    shared.wake();
                    continue;
                }
                Ok((0, length)) if length > 0 => remaining = length,
                _ => break,
            }
        }
        let limit = if shared.scraper {
            remaining.min(4096)
        } else {
            4096
        };
        let mut count = 0;
        // SAFETY: Dedicated thread owns reads; buffer is valid for the synchronous call.
        if unsafe {
            ReadFile(
                shared.output.0,
                buffer.as_mut_ptr(),
                u32::try_from(limit).unwrap_or(4096),
                &raw mut count,
                ptr::null_mut(),
            )
        } == 0
            || count == 0
        {
            break;
        }
        remaining = remaining.saturating_sub(count as usize);
        v7_platform_windows::desktop::trace_mark(3);
        for byte in buffer.iter().take(usize::try_from(count).unwrap_or(0)) {
            let write = shared.write.load(Ordering::Relaxed);
            while write.wrapping_sub(shared.read.load(Ordering::Acquire)) == CAP {
                if shared.stop.load(Ordering::Acquire) {
                    break;
                }
                // SAFETY: Yield while the UI consumes the bounded ring.
                unsafe {
                    Sleep(1);
                }
            }
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
            if let Some(slot) = shared.bytes.get(write % CAP) {
                slot.store(*byte, Ordering::Relaxed);
            }
            shared.write.store(write.wrapping_add(1), Ordering::Release);
        }
        v7_platform_windows::desktop::trace_mark(4);
        shared.wake();
    }
    shared.done.store(true, Ordering::Release);
    shared.wake();
    0
}

unsafe extern "system" fn waiter(context: *mut core::ffi::c_void) -> u32 {
    // SAFETY: The Backend joins this thread before releasing Shared or child.
    let shared = unsafe { &*context.cast::<Shared>() };
    // SAFETY: The child handle remains live through this wait.
    unsafe {
        WaitForSingleObject(shared.process.load(Ordering::Acquire) as HANDLE, INFINITE);
    }
    // Always signal termination even if an earlier output wake has been consumed.
    shared.pending.store(false, Ordering::Release);
    shared.wake();
    0
}

/// Voyager7 provider preference. Bundled requests still permit system fallback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preference {
    #[default]
    Auto,
    Bundled,
    System,
    Scraper,
}
fn load_library(path: &[u16]) -> Result<Api, u32> {
    let drive = path.get(1) == Some(&58) && path.get(2).is_some_and(|&c| c == 92 || c == 47);
    let unc = path.starts_with(&[92, 92]);
    if (!drive && !unc) || path.last() != Some(&0) {
        return Err(87);
    }
    // SAFETY: Caller supplies an absolute, NUL-terminated path. Restrict dependent
    // DLL resolution to this directory and System32, never the current directory.
    let module = Module(unsafe {
        windows_sys::Win32::System::LibraryLoader::LoadLibraryExW(
            path.as_ptr(),
            ptr::null_mut(),
            0x100 | 0x800,
        )
    });
    if module.0.is_null() {
        return Err(unsafe { GetLastError() });
    }
    // SAFETY: The pinned sidecar exports these ABI-compatible entry points.
    let mut api = unsafe { Api::from_module(module.0, true) }.ok_or(127_u32)?;
    api.module = Some(module);
    Ok(api)
}
fn os_version() -> Result<(u32, u32, u32), u32> {
    // RtlGetVersion is resolved at runtime, avoiding manifest-version lies and
    // introducing no Windows 10 imports. OSVERSIONINFOW is five DWORDs + WCHAR[128].
    let mut version = [0_u32; 69];
    *version.first_mut().ok_or(87_u32)? = 276;
    // SAFETY: ntdll is process resident; buffer has the OSVERSIONINFOW ABI.
    unsafe {
        let module = GetModuleHandleW(w!("ntdll.dll"));
        let address = GetProcAddress(module, c"RtlGetVersion".as_ptr().cast()).ok_or(50_u32)?;
        let get_version = core::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(*mut u32) -> i32,
        >(address);
        if get_version(version.as_mut_ptr()) < 0 {
            return Err(50);
        }
    }
    let &[_, major, minor, build, ..] = version.as_slice() else {
        return Err(50);
    };
    Ok((major, minor, build))
}

pub(super) fn is_win7() -> bool {
    matches!(os_version(), Ok((6, 1, _)))
}

fn bundled_api() -> Result<Api, u32> {
    if os_version()?.2 < 17763 {
        return Err(50);
    }
    let mut path = vec![0_u16; 32768];
    // SAFETY: Writable module filename buffer, checked for truncation.
    let count = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            ptr::null_mut(),
            path.as_mut_ptr(),
            32768,
        )
    } as usize;
    if count == 0 || count >= path.len() {
        return Err(87);
    }
    path.truncate(count);
    let end = path.iter().rposition(|&c| c == 92).ok_or(87_u32)? + 1;
    path.truncate(end);
    path.extend("OpenConsole.exe".encode_utf16().chain(Some(0)));
    // SAFETY: Absolute terminated sibling filename, no search involved.
    if unsafe { windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(path.as_ptr()) }
        == u32::MAX
    {
        return Err(2);
    }
    path.truncate(end);
    path.extend("conpty.dll".encode_utf16().chain(Some(0)));
    load_library(&path)
}

// These callbacks own no pseudoconsole; the scraper uses the pipe transport only.
unsafe extern "system" fn scraper_create(
    _: COORD,
    _: HANDLE,
    _: HANDLE,
    _: u32,
    _: *mut isize,
) -> i32 {
    0
}
unsafe extern "system" fn scraper_resize(_: isize, _: COORD) -> i32 {
    0
}
unsafe extern "system" fn scraper_close(_: isize) {}
fn scraper_api() -> Api {
    Api {
        scraper: true,
        adopted: false,
        create: scraper_create,
        resize: scraper_resize,
        close: scraper_close,
        clear: None,
        release: None,
        show_hide: None,
        reparent: None,
        module: None,
    }
}

/// Conhost opened a handed-over client without `PROCESS_TERMINATE`; closing
/// a tab ends its program as with any other tab, so reopen it by id.
fn client(original: Handle) -> Handle {
    use windows_sys::Win32::System::Threading::{
        GetProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE,
    };
    // SAFETY: Queries and opens by id while the original handle keeps the id live.
    unsafe {
        let id = GetProcessId(original.0);
        let reopened = OpenProcess(
            PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            id,
        );
        if id != 0 && !reopened.is_null() {
            return Handle(reopened);
        }
    }
    original
}
fn image_name(process: &Handle) -> alloc::string::String {
    let mut path = vec![0_u16; 32768];
    let mut length = 32768_u32;
    // SAFETY: The handle allows limited queries; the buffer length is passed.
    if unsafe {
        windows_sys::Win32::System::Threading::QueryFullProcessImageNameW(
            process.0,
            0,
            path.as_mut_ptr(),
            &raw mut length,
        )
    } != 0
    {
        alloc::string::String::from_utf16_lossy(path.get(..length as usize).unwrap_or_default())
    } else {
        alloc::string::String::from("(default terminal handoff)")
    }
}
/// The handles winconpty keeps for a pseudoconsole (its `PseudoConsole`),
/// owned here for a received console. Closing the signal pipe asks the host
/// to close its clients; the reference keeps the session alive until then.
struct Adopted {
    signal: Handle,
    reference: Handle,
    _server: Handle,
}
/// `PTY_SIGNAL_*` packets: little-endian u16 words on the signal pipe.
fn signal(console: isize, words: &[u16]) -> i32 {
    let mut bytes = [0_u8; 6];
    for (chunk, word) in bytes.chunks_exact_mut(2).zip(words) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    signal_bytes(
        console,
        bytes.get(..words.len().min(3) * 2).unwrap_or_default(),
    )
}
fn signal_bytes(console: isize, bytes: &[u8]) -> i32 {
    // SAFETY: `console` is the boxed Adopted record, live until `adopted_close`.
    let pipe = unsafe { &*(console as *const Adopted) }.signal.0;
    let mut written = 0;
    // SAFETY: Synchronous write of a bounded local buffer to our signal pipe.
    if unsafe {
        WriteFile(
            pipe,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).unwrap_or(0),
            &raw mut written,
            ptr::null_mut(),
        )
    } == 0
    {
        // SAFETY: Reads the failed write's error.
        return (0x8007_0000 | (unsafe { GetLastError() } & 0xffff)).cast_signed();
    }
    0
}
unsafe extern "system" fn adopted_resize(console: isize, size: COORD) -> i32 {
    // PTY_SIGNAL_RESIZE_WINDOW.
    signal(
        console,
        &[8, size.X.cast_unsigned(), size.Y.cast_unsigned()],
    )
}
unsafe extern "system" fn adopted_clear(console: isize, keep_cursor_row: i32) -> i32 {
    // PTY_SIGNAL_CLEAR_WINDOW.
    signal(console, &[2, u16::from(keep_cursor_row != 0)])
}
unsafe extern "system" fn adopted_show_hide(console: isize, show: i32) -> i32 {
    // PTY_SIGNAL_SHOWHIDE_WINDOW.
    signal(console, &[1, u16::from(show != 0)])
}
unsafe extern "system" fn adopted_reparent(console: isize, owner: HWND) -> i32 {
    // PTY_SIGNAL_REPARENT_WINDOW: the id, then the HWND as a packed u64.
    let mut bytes = [0_u8; 10];
    let packet = 3_u16
        .to_le_bytes()
        .into_iter()
        .chain((owner as u64).to_le_bytes());
    for (slot, byte) in bytes.iter_mut().zip(packet) {
        *slot = byte;
    }
    signal_bytes(console, &bytes)
}
unsafe extern "system" fn adopted_release(console: isize) -> i32 {
    // SAFETY: The boxed Adopted record is live until `adopted_close`; only
    // the owning ConPty calls into it.
    let adopted = unsafe { &mut *(console as *mut Adopted) };
    // As ConptyReleasePseudoConsole: the host exits after its last client.
    adopted.reference = Handle::default();
    0
}
unsafe extern "system" fn adopted_close(console: isize) {
    if console != 0 {
        // SAFETY: Created by Box::into_raw in `adopt`; closed exactly once by Drop.
        drop(unsafe { Box::from_raw(console as *mut Adopted) });
    }
}

fn scraper_frame(pipe: HANDLE) -> Result<(u8, usize), u32> {
    let mut header = [0_u8; 5];
    let mut offset = 0;
    while offset < header.len() {
        let tail = header.get_mut(offset..).ok_or(87_u32)?;
        let mut count = 0;
        // SAFETY: Writable header tail with its exact length; synchronous pipe read.
        if unsafe {
            ReadFile(
                pipe,
                tail.as_mut_ptr(),
                u32::try_from(tail.len()).map_err(|_| 87_u32)?,
                &raw mut count,
                ptr::null_mut(),
            )
        } == 0
            || count == 0
        {
            return Err(109);
        }
        offset += count as usize;
    }
    let length = u32::from_le_bytes(
        header
            .get(1..5)
            .ok_or(87_u32)?
            .try_into()
            .map_err(|_| 87_u32)?,
    );
    if length > 8 * 1024 * 1024 {
        return Err(87);
    }
    Ok((header.first().copied().ok_or(87_u32)?, length as usize))
}

/// The legacy-colour filter writes into the front of the shared output queue.
fn colors_out(queued: &mut [u8; crate::inbox_output::InboxOutput::MAX_OUTPUT]) -> &mut [u8; 10] {
    queued
        .first_chunk_mut::<10>()
        .unwrap_or_else(|| unreachable!())
}
