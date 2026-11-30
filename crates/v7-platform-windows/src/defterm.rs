//! Voyager7 as Windows' default terminal application (ADR 0014).
//!
//! Conhost hands a new console to the `DelegationConsole` class (`OpenConsole`,
//! `IConsoleHandoff`), which hands its pseudoconsole to the
//! `DelegationTerminal` class: here `voyager7.exe -Embedding`, serving
//! `ITerminalHandoff3`. Everything is per user (`HKCU`) and written only when
//! the user picks an entry. When Windows Terminal's package is installed it
//! already serves `OpenConsole`'s class and the handoff proxies; otherwise the
//! bundled `OpenConsole.exe` and `OpenConsoleProxy.dll` are registered while
//! Voyager7 is the default.
use alloc::{boxed::Box, format, string::String, vec, vec::Vec};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
};
use v7_core::default_terminal::{
    self as model, Choice, Guid, Handoff, OPENCONSOLE, PROXIED, PROXY_STUB, Previous, VOYAGER7,
    WINDOWS_TERMINAL,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE},
    System::{
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        Pipes::CreatePipe,
        Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_SZ,
            RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW,
            RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetValueExW,
        },
        Threading::{CreateEventW, GetCurrentProcess, SetEvent, WaitForSingleObject},
    },
};
use windows_sys::core::{GUID, w};

const STARTUP: &str = "Console\\%%Startup";
const CONSOLE_VALUE: &str = "DelegationConsole";
const TERMINAL_VALUE: &str = "DelegationTerminal";
const STATE: &str = "Software\\Voyager7";
const PREVIOUS: &str = "DefaultTerminalPrevious";
const SETTINGS_KEY: &str = "SOFTWARE\\Microsoft\\SystemSettings\\SettingId\\SystemSettings_Developer_Mode_Setting_DefaultTerminalApp";
const PACKAGED: &str = "SOFTWARE\\Classes\\PackagedCom\\ClassIndex\\";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn class_key(guid: Guid) -> String {
    format!("Software\\Classes\\CLSID\\{}", guid.braced())
}
fn interface_key(guid: Guid) -> String {
    format!("Software\\Classes\\Interface\\{}", guid.braced())
}

/// One string value: `None` when it does not exist.
pub(crate) fn read(root: HKEY, key: &str, name: Option<&str>) -> Option<String> {
    let mut data = vec![0_u16; 2048];
    let mut size = 4096_u32;
    let name = name.map(wide);
    // SAFETY: Terminated strings; the output buffer is writable for `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            name.as_ref().map_or(ptr::null(), Vec::as_ptr),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    (status == 0).then(|| {
        String::from_utf16_lossy(
            data.get(..(size as usize / 2).saturating_sub(1))
                .unwrap_or_default(),
        )
    })
}
pub(crate) fn write(key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let mut handle = ptr::null_mut();
    let value = wide(value);
    let name = name.map(wide);
    // SAFETY: Terminated strings, a writable handle output, and a readable value
    // buffer of the given byte length; the handle is closed here.
    let status = unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            ptr::null(),
            0,
            KEY_SET_VALUE,
            ptr::null(),
            &raw mut handle,
            ptr::null_mut(),
        );
        if status != 0 {
            status
        } else {
            let status = RegSetValueExW(
                handle,
                name.as_ref().map_or(ptr::null(), Vec::as_ptr),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                u32::try_from(value.len() * 2).unwrap_or(0),
            );
            RegCloseKey(handle);
            status
        }
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("HKCU\\{key}: registry error {status}"))
    }
}
pub(crate) fn delete_value(key: &str, name: &str) {
    let mut handle = ptr::null_mut();
    // SAFETY: Terminated strings and a writable handle output, closed here.
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            KEY_SET_VALUE,
            &raw mut handle,
        ) == 0
        {
            RegDeleteValueW(handle, wide(name).as_ptr());
            RegCloseKey(handle);
        }
    }
}
fn delete_tree(key: &str) {
    // SAFETY: Terminated per-user key path.
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr());
    }
}
/// A key's (subkey, value) counts; zeros when it does not exist.
fn counts(root: HKEY, key: &str) -> (u32, u32) {
    let mut handle = ptr::null_mut();
    let (mut keys, mut values) = (0, 0);
    // SAFETY: Terminated path, writable handle and count outputs; closed here.
    unsafe {
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &raw mut handle) != 0 {
            return (0, 0);
        }
        RegQueryInfoKeyW(
            handle,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
            &raw mut keys,
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut values,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        RegCloseKey(handle);
    }
    (keys, values)
}
/// Forget the remembered values, and Voyager7's state key when that was all
/// it held.
fn forget_previous() {
    delete_value(STATE, PREVIOUS);
    if exists(HKEY_CURRENT_USER, STATE) && counts(HKEY_CURRENT_USER, STATE) == (0, 0) {
        // SAFETY: Terminated per-user path of an empty key.
        unsafe {
            windows_sys::Win32::System::Registry::RegDeleteKeyW(
                HKEY_CURRENT_USER,
                wide(STATE).as_ptr(),
            );
        }
    }
}
fn exists(root: HKEY, key: &str) -> bool {
    let mut handle = ptr::null_mut();
    // SAFETY: Terminated path and writable handle output; closed here.
    unsafe {
        let found = RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &raw mut handle) == 0;
        if found {
            RegCloseKey(handle);
        }
        found
    }
}

/// Whether Settings offers a default terminal: console delegation (this
/// module), or the hook where Windows has none (ADR 0015, `defterm_hook`).
#[must_use]
pub fn available() -> bool {
    supported() || crate::defterm_hook::available()
}

/// Whether this Windows hands consoles to another terminal (never Windows 7).
#[must_use]
pub fn supported() -> bool {
    model::supported(
        crate::caption::build(),
        exists(HKEY_LOCAL_MACHINE, SETTINGS_KEY),
    )
}
fn packaged(class: Guid) -> bool {
    counts(HKEY_LOCAL_MACHINE, &format!("{PACKAGED}{}", class.braced())).0 != 0
}
/// Windows Terminal's package serves its terminal class.
#[must_use]
pub fn windows_terminal() -> bool {
    packaged(WINDOWS_TERMINAL)
}
/// The program behind an entry, for its icon and version: `conhost.exe`,
/// or Windows Terminal's executable in its package.
pub(crate) fn program(choice: Choice) -> Option<String> {
    match choice {
        Choice::Conhost => Some(crate::profiles::expand(
            "%SystemRoot%\\System32\\conhost.exe",
        )),
        Choice::WindowsTerminal => {
            let package = package(WINDOWS_TERMINAL)?;
            Some(format!("{}\\WindowsTerminal.exe", package_path(&package)?))
        }
        _ => None,
    }
}
/// Windows Terminal's package version, as its own list shows it.
pub(crate) fn package_version(choice: Choice) -> Option<String> {
    if choice != Choice::WindowsTerminal {
        return None;
    }
    // `Microsoft.WindowsTerminal_1.25.2733.0_x64__8wekyb3d8bbwe`
    package(WINDOWS_TERMINAL)?
        .split('_')
        .nth(1)
        .map(String::from)
}
/// The full name of the package serving `class`.
fn package(class: Guid) -> Option<String> {
    use windows_sys::Win32::System::Registry::RegEnumKeyExW;
    let key = wide(&format!("{PACKAGED}{}", class.braced()));
    let mut handle = ptr::null_mut();
    let mut name = [0_u16; 256];
    let mut length = 256_u32;
    // SAFETY: Terminated path, writable handle and name outputs; closed here.
    unsafe {
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            0,
            KEY_READ,
            &raw mut handle,
        ) != 0
        {
            return None;
        }
        let status = RegEnumKeyExW(
            handle,
            0,
            name.as_mut_ptr(),
            &raw mut length,
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        RegCloseKey(handle);
        (status == 0)
            .then(|| String::from_utf16_lossy(name.get(..length as usize).unwrap_or_default()))
    }
}
/// `GetPackagePathByFullName` (Windows 8.1 and later), loaded when used.
fn package_path(full: &str) -> Option<String> {
    // SAFETY: kernel32 is loaded in every process; the export has this
    // signature; the buffers outlive the calls.
    unsafe {
        let kernel = LoadLibraryW(w!("kernel32.dll"));
        if kernel.is_null() {
            return None;
        }
        let address = GetProcAddress(kernel, c"GetPackagePathByFullName".as_ptr().cast())?;
        let get: unsafe extern "system" fn(*const u16, *mut u32, *mut u16) -> i32 =
            core::mem::transmute(address);
        let name = wide(full);
        let mut length = 1024_u32;
        let mut buffer = vec![0_u16; 1024];
        if get(name.as_ptr(), &raw mut length, buffer.as_mut_ptr()) != 0 {
            return None;
        }
        let end = buffer.iter().position(|c| *c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(
            buffer.get(..end).unwrap_or_default(),
        ))
    }
}
fn values() -> (Option<String>, Option<String>) {
    (
        read(HKEY_CURRENT_USER, STARTUP, Some(CONSOLE_VALUE)),
        read(HKEY_CURRENT_USER, STARTUP, Some(TERMINAL_VALUE)),
    )
}
/// The current per-user choice.
#[must_use]
pub fn current() -> Choice {
    if !supported() {
        return crate::defterm_hook::current();
    }
    let (console, terminal) = values();
    Choice::of(
        console.as_deref().and_then(Guid::parse),
        terminal.as_deref().and_then(Guid::parse),
    )
}
/// The entries to offer, each with its name, read live: Windows Terminal only
/// when installed, and the current pair as it really is (another channel or
/// `Other (…)`) when it is none of them. The second value is the current index.
#[must_use]
pub fn entries() -> (Vec<(Choice, String)>, usize) {
    if !supported() {
        return crate::defterm_hook::entries();
    }
    let mut list: Vec<(Choice, String)> = [Choice::Windows, Choice::Conhost, Choice::Voyager7]
        .into_iter()
        .map(|c| (c, String::from(c.label())))
        .collect();
    if windows_terminal() {
        let c = Choice::WindowsTerminal;
        list.push((c, String::from(c.label())));
    }
    let (console, terminal) = values();
    let (console, terminal) = (
        console.as_deref().and_then(Guid::parse),
        terminal.as_deref().and_then(Guid::parse),
    );
    let current = Choice::of(console, terminal);
    let index = if let Some(i) = list.iter().position(|(c, _)| *c == current) {
        i
    } else {
        list.push((current, model::describe(console, terminal)));
        list.len() - 1
    };
    (list, index)
}
/// When Voyager7 had been chosen here and another app changed the pair since
/// (Windows Terminal's Settings writes its own choice back on every Save),
/// forget the remembered values and remove the registrations the new pair no
/// longer uses. Returns the new default's name when that happened.
#[must_use]
pub fn reconcile() -> Option<String> {
    if !supported() {
        return None;
    }
    let remembered = read(HKEY_CURRENT_USER, STATE, Some(PREVIOUS)).is_some();
    let (console, terminal) = values();
    let (console, terminal) = (
        console.as_deref().and_then(Guid::parse),
        terminal.as_deref().and_then(Guid::parse),
    );
    if !model::changed_elsewhere(Choice::of(console, terminal), remembered) {
        return None;
    }
    let unused = model::unused(console, terminal, packaged(OPENCONSOLE));
    if let Some(owner) =
        server(VOYAGER7, "LocalServer32").and_then(|path| directory_of(&path).map(String::from))
    {
        if unused.terminal && owned_by(VOYAGER7, "LocalServer32", &owner, "voyager7.exe") {
            delete_tree(&class_key(VOYAGER7));
        }
        if unused.console {
            unregister_console(&owner);
        }
    }
    forget_previous();
    Some(model::describe(console, terminal))
}
fn directory_of(path: &str) -> Option<&str> {
    path.trim_matches('"')
        .rsplit_once('\\')
        .map(|(directory, _)| directory)
}
/// The `LocalServer32`/`InprocServer32` file of a per-user class.
fn server(class: Guid, kind: &str) -> Option<String> {
    let command = read(
        HKEY_CURRENT_USER,
        &format!("{}\\{kind}", class_key(class)),
        None,
    )?;
    // `"C:\dir\file.exe" args` or a bare path.
    let path = command
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
        .map_or(command.as_str(), |(path, _)| path);
    Some(String::from(path))
}
fn owned_by(class: Guid, kind: &str, directory: &str, file: &str) -> bool {
    server(class, kind).is_some_and(|path| {
        directory_of(&path).is_some_and(|d| d.eq_ignore_ascii_case(directory))
            && path
                .rsplit('\\')
                .next()
                .is_some_and(|f| f.eq_ignore_ascii_case(file))
    })
}

/// Make `choice` the default terminal. Voyager7's terminal class runs
/// `voyager7.exe` from `directory` with `arguments`; COM appends `-Embedding`.
/// `local` registers the bundled `OpenConsole` and proxy even when Windows
/// Terminal's package serves them (diagnostics).
/// # Errors
/// Returns why the choice cannot be made or the registry error.
pub fn set(choice: Choice, directory: &str, arguments: &str, local: bool) -> Result<(), String> {
    if !supported() {
        return crate::defterm_hook::set(choice, directory, arguments);
    }
    let (console, terminal) = choice
        .pair()
        .ok_or_else(|| String::from("That terminal cannot be chosen here."))?;
    let before = current();
    if choice == Choice::Voyager7 {
        register(directory, arguments, local)?;
        if before != Choice::Voyager7 {
            let (console, terminal) = values();
            write(
                STATE,
                Some(PREVIOUS),
                &Previous { console, terminal }.encode(),
            )?;
        }
    }
    write(STARTUP, Some(CONSOLE_VALUE), &console.braced())?;
    write(STARTUP, Some(TERMINAL_VALUE), &terminal.braced())?;
    if choice != Choice::Voyager7 {
        forget_previous();
        if let Some(owner) =
            server(VOYAGER7, "LocalServer32").and_then(|path| directory_of(&path).map(String::from))
        {
            unregister(&owner);
        }
    }
    Ok(())
}
fn register(directory: &str, arguments: &str, local: bool) -> Result<(), String> {
    let exe = format!("{directory}\\voyager7.exe");
    let key = class_key(VOYAGER7);
    write(&key, None, "Voyager7 default terminal handoff")?;
    let command = if arguments.is_empty() {
        format!("\"{exe}\"")
    } else {
        format!("\"{exe}\" {arguments}")
    };
    write(&format!("{key}\\LocalServer32"), None, &command)?;
    if packaged(OPENCONSOLE) && !local {
        // Windows Terminal serves OpenConsole's class and the proxies; a
        // per-user copy would only shadow its newer OpenConsole.
        unregister_console(directory);
        return Ok(());
    }
    let console = format!("{directory}\\OpenConsole.exe");
    let proxy = format!("{directory}\\OpenConsoleProxy.dll");
    for file in [&console, &proxy] {
        // SAFETY: Attribute query of a terminated path.
        if unsafe {
            windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(wide(file).as_ptr())
        } == u32::MAX
        {
            return Err(format!(
                "{file} is missing. Install the newer ConPTY component (or Windows Terminal) to make Voyager7 the default terminal."
            ));
        }
    }
    let key = class_key(OPENCONSOLE);
    write(&key, None, "OpenConsole (Voyager7)")?;
    write(
        &format!("{key}\\LocalServer32"),
        None,
        &format!("\"{console}\""),
    )?;
    let key = class_key(PROXY_STUB);
    write(&key, None, "OpenConsoleHandoffProxy (Voyager7)")?;
    write(&format!("{key}\\InprocServer32"), None, &proxy)?;
    write(
        &format!("{key}\\InprocServer32"),
        Some("ThreadingModel"),
        "Both",
    )?;
    for interface in PROXIED {
        let key = interface_key(interface);
        write(
            &format!("{key}\\ProxyStubClsid32"),
            None,
            &PROXY_STUB.braced(),
        )?;
    }
    Ok(())
}
/// Remove the console-side classes registered from `directory`.
fn unregister_console(directory: &str) {
    if owned_by(OPENCONSOLE, "LocalServer32", directory, "OpenConsole.exe") {
        delete_tree(&class_key(OPENCONSOLE));
    }
    if owned_by(
        PROXY_STUB,
        "InprocServer32",
        directory,
        "OpenConsoleProxy.dll",
    ) {
        for interface in PROXIED {
            let key = interface_key(interface);
            if read(HKEY_CURRENT_USER, &format!("{key}\\ProxyStubClsid32"), None)
                .is_some_and(|clsid| Guid::parse(&clsid) == Some(PROXY_STUB))
            {
                delete_tree(&key);
            }
        }
        delete_tree(&class_key(PROXY_STUB));
    }
}
/// Remove every class registered from `directory`.
fn unregister(directory: &str) {
    if owned_by(VOYAGER7, "LocalServer32", directory, "voyager7.exe") {
        delete_tree(&class_key(VOYAGER7));
    }
    unregister_console(directory);
}

/// Uninstall of `directory`: when Voyager7 from this directory is still the
/// default, put back what was there before (or "Let Windows decide"), then
/// remove the classes registered from it. Another copy's registration and
/// another terminal's choice are left alone.
pub fn uninstall(directory: &str) {
    let owner =
        server(VOYAGER7, "LocalServer32").and_then(|path| directory_of(&path).map(String::from));
    if owner
        .as_deref()
        .is_some_and(|o| !o.eq_ignore_ascii_case(directory))
    {
        return;
    }
    let previous =
        read(HKEY_CURRENT_USER, STATE, Some(PREVIOUS)).and_then(|t| Previous::decode(&t));
    if let Some(restore) = model::uninstall_restore(current(), previous.as_ref()) {
        for (name, value) in [
            (CONSOLE_VALUE, restore.console),
            (TERMINAL_VALUE, restore.terminal),
        ] {
            match value {
                Some(value) => {
                    let _ = write(STARTUP, Some(name), &value);
                }
                None => delete_value(STARTUP, name),
            }
        }
    }
    forget_previous();
    unregister(directory);
}

/// A console received through `ITerminalHandoff3`. Its handles are this
/// process's; dropping it unused closes them, which ends the console.
#[derive(Debug)]
pub struct Received {
    handoff: Option<Handoff>,
    /// The console title conhost read from the shortcut or the executable.
    pub title: String,
}
impl Received {
    #[must_use]
    pub fn handoff(&self) -> Option<Handoff> {
        self.handoff
    }
    /// Hand the handles to their new owner.
    #[must_use]
    pub fn take(mut self) -> Option<Handoff> {
        self.handoff.take()
    }
}
impl Drop for Received {
    fn drop(&mut self) {
        if let Some(h) = self.handoff.take() {
            close(&h);
        }
    }
}
fn close(h: &Handoff) {
    for handle in [h.input, h.output, h.signal, h.reference, h.server, h.client] {
        // SAFETY: These handles belong to this process and are closed once.
        unsafe {
            CloseHandle(handle as HANDLE);
        }
    }
}

#[repr(C)]
struct StartupInfo {
    title: *const u16,
    icon_path: *const u16,
    icon_index: i32,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    x_count_chars: u32,
    y_count_chars: u32,
    fill_attribute: u32,
    flags: u32,
    show_window: u16,
}
type QueryInterface = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
type Count = unsafe extern "system" fn(*mut c_void) -> u32;
#[repr(C)]
struct FactoryTable {
    query: QueryInterface,
    add_ref: Count,
    release: Count,
    create:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> i32,
    lock: unsafe extern "system" fn(*mut c_void, i32) -> i32,
}
#[repr(C)]
struct HandoffTable {
    query: QueryInterface,
    add_ref: Count,
    release: Count,
    establish: unsafe extern "system" fn(
        *mut c_void,
        *mut HANDLE,
        *mut HANDLE,
        HANDLE,
        HANDLE,
        HANDLE,
        HANDLE,
        *const StartupInfo,
    ) -> i32,
}
#[repr(C)]
struct Object<T: 'static> {
    table: &'static T,
}
static FACTORY: Object<FactoryTable> = Object {
    table: &FactoryTable {
        query: factory_query,
        add_ref: static_add_ref,
        release: static_release,
        create: factory_create,
        lock: factory_lock,
    },
};
static TERMINAL: Object<HandoffTable> = Object {
    table: &HandoffTable {
        query: terminal_query,
        add_ref: terminal_add_ref,
        release: terminal_release,
        establish,
    },
};
static REFERENCES: AtomicU32 = AtomicU32::new(0);
/// Events: the handoff arrived, and the caller released the terminal object.
static ARRIVED: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static RELEASED: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static RESULT: AtomicPtr<Received> = AtomicPtr::new(ptr::null_mut());

const E_NOINTERFACE: i32 = 0x8000_4002_u32.cast_signed();
const E_INVALIDARG: i32 = 0x8007_0057_u32.cast_signed();
const E_UNEXPECTED: i32 = 0x8000_FFFF_u32.cast_signed();
const CLASS_E_NOAGGREGATION: i32 = 0x8004_0110_u32.cast_signed();
const IID_IUNKNOWN: GUID = GUID::from_u128(0x0000_0000_0000_0000_c000_0000_0000_0046);
const IID_ICLASSFACTORY: GUID = GUID::from_u128(0x0000_0001_0000_0000_c000_0000_0000_0046);
fn com(guid: Guid) -> GUID {
    GUID {
        data1: guid.data1,
        data2: guid.data2,
        data3: guid.data3,
        data4: guid.data4,
    }
}
fn same(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}
unsafe extern "system" fn static_add_ref(_: *mut c_void) -> u32 {
    2
}
unsafe extern "system" fn static_release(_: *mut c_void) -> u32 {
    1
}
unsafe extern "system" fn factory_query(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> i32 {
    if out.is_null() || iid.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: COM passes a readable IID and a writable interface slot.
    unsafe {
        if same(&*iid, &IID_IUNKNOWN) || same(&*iid, &IID_ICLASSFACTORY) {
            *out = this;
            return 0;
        }
        *out = ptr::null_mut();
    }
    E_NOINTERFACE
}
unsafe extern "system" fn factory_create(
    _: *mut c_void,
    outer: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> i32 {
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    // SAFETY: Forwarded COM arguments; the terminal object is static.
    unsafe { terminal_query(ptr::from_ref(&TERMINAL).cast_mut().cast(), iid, out) }
}
unsafe extern "system" fn factory_lock(_: *mut c_void, _: i32) -> i32 {
    0
}
unsafe extern "system" fn terminal_query(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> i32 {
    if out.is_null() || iid.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: COM passes a readable IID and a writable interface slot.
    unsafe {
        if same(&*iid, &IID_IUNKNOWN) || same(&*iid, &com(model::ITERMINAL_HANDOFF3)) {
            REFERENCES.fetch_add(1, Ordering::AcqRel);
            *out = this;
            return 0;
        }
        *out = ptr::null_mut();
    }
    E_NOINTERFACE
}
unsafe extern "system" fn terminal_add_ref(_: *mut c_void) -> u32 {
    REFERENCES.fetch_add(1, Ordering::AcqRel) + 1
}
unsafe extern "system" fn terminal_release(_: *mut c_void) -> u32 {
    let left = REFERENCES.fetch_sub(1, Ordering::AcqRel).saturating_sub(1);
    if left == 0 {
        let event = RELEASED.load(Ordering::Acquire);
        if !event.is_null() {
            // SAFETY: The event lives until `serve` returns, after this wait.
            unsafe {
                SetEvent(event);
            }
        }
    }
    left
}
fn duplicate(handle: HANDLE) -> Option<u64> {
    let mut copy = ptr::null_mut();
    // SAFETY: COM's [in] handle is valid for the call; the copy is ours.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &raw mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    } != 0;
    (ok && !copy.is_null()).then_some(copy as u64)
}
/// A `BSTR`'s text: its length in bytes sits just before the characters.
unsafe fn bstr(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: The caller passes a live BSTR, whose u32 byte length precedes it.
    unsafe {
        let bytes = u32::from_le_bytes(text.cast::<u8>().sub(4).cast::<[u8; 4]>().read());
        let count = (bytes / 2).min(32768) as usize;
        String::from_utf16_lossy(core::slice::from_raw_parts(text, count))
    }
}
/// `ITerminalHandoff3::EstablishPtyHandoff`: create the two pipes, give the
/// console its ends, keep ours and copies of the [in] handles (COM closes its
/// own when the call returns, and the [out] ends once marshaled).
#[allow(clippy::too_many_arguments)] // The COM method's own signature.
unsafe extern "system" fn establish(
    _: *mut c_void,
    input: *mut HANDLE,
    output: *mut HANDLE,
    signal: HANDLE,
    reference: HANDLE,
    server: HANDLE,
    client: HANDLE,
    info: *const StartupInfo,
) -> i32 {
    if input.is_null() || output.is_null() {
        return E_INVALIDARG;
    }
    if !RESULT.load(Ordering::Acquire).is_null() {
        return E_UNEXPECTED;
    }
    let (mut console_in, mut ours_in) = (ptr::null_mut(), ptr::null_mut());
    let (mut ours_out, mut console_out) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: Writable handle outputs; non-inheritable anonymous pipes.
    let piped = unsafe {
        CreatePipe(&raw mut console_in, &raw mut ours_in, ptr::null(), 65536) != 0
            && CreatePipe(&raw mut ours_out, &raw mut console_out, ptr::null(), 65536) != 0
    };
    let copies = [
        duplicate(signal),
        duplicate(reference),
        duplicate(server),
        duplicate(client),
    ];
    let [Some(signal), Some(reference), Some(server), Some(client)] = copies else {
        for handle in copies.into_iter().flatten() {
            // SAFETY: Our own copies, closed once.
            unsafe {
                CloseHandle(handle as HANDLE);
            }
        }
        for handle in [console_in, ours_in, ours_out, console_out] {
            if !handle.is_null() {
                // SAFETY: Our own pipe ends, closed once.
                unsafe {
                    CloseHandle(handle);
                }
            }
        }
        return E_UNEXPECTED;
    };
    if !piped {
        close(&Handoff {
            input: ours_in as u64,
            output: ours_out as u64,
            signal,
            reference,
            server,
            client,
        });
        return E_UNEXPECTED;
    }
    // SAFETY: COM passes the startup information for the duration of the call.
    let title = unsafe { info.as_ref().map(|i| bstr(i.title)).unwrap_or_default() };
    let received = Box::new(Received {
        handoff: Some(Handoff {
            input: ours_in as u64,
            output: ours_out as u64,
            signal,
            reference,
            server,
            client,
        }),
        title,
    });
    RESULT.store(Box::into_raw(received), Ordering::Release);
    // SAFETY: Writable [out] slots; COM marshals and then owns these ends.
    unsafe {
        *input = console_in;
        *output = console_out;
        let event = ARRIVED.load(Ordering::Acquire);
        if !event.is_null() {
            SetEvent(event);
        }
    }
    0
}

type Initialize = unsafe extern "system" fn(*const c_void, u32) -> i32;
type Register = unsafe extern "system" fn(*const GUID, *mut c_void, u32, u32, *mut u32) -> i32;
type Revoke = unsafe extern "system" fn(u32) -> i32;
type Uninitialize = unsafe extern "system" fn();

/// Serve Voyager7's terminal class until one console arrives (`-Embedding`).
/// # Errors
/// Returns the COM failure, or 1460 (timeout) when no handoff arrives.
pub fn serve(timeout_ms: u32) -> Result<Received, u32> {
    // SAFETY: ole32 exports with their documented signatures; the static
    // class objects outlive the registration, which is revoked before return.
    unsafe {
        let module = LoadLibraryW(w!("ole32.dll"));
        if module.is_null() {
            return Err(126);
        }
        let find =
            |name: &core::ffi::CStr| GetProcAddress(module, name.as_ptr().cast()).ok_or(127_u32);
        let initialize: Initialize = core::mem::transmute(find(c"CoInitializeEx")?);
        let register: Register = core::mem::transmute(find(c"CoRegisterClassObject")?);
        let revoke: Revoke = core::mem::transmute(find(c"CoRevokeClassObject")?);
        let uninitialize: Uninitialize = core::mem::transmute(find(c"CoUninitialize")?);
        let arrived = CreateEventW(ptr::null(), 1, 0, ptr::null());
        let released = CreateEventW(ptr::null(), 1, 0, ptr::null());
        if arrived.is_null() || released.is_null() {
            return Err(8);
        }
        ARRIVED.store(arrived, Ordering::Release);
        RELEASED.store(released, Ordering::Release);
        // COINIT_MULTITHREADED: the call arrives on an RPC thread.
        let hr = initialize(ptr::null(), 0);
        if hr < 0 {
            return Err(hr.cast_unsigned());
        }
        let mut cookie = 0;
        let class = com(VOYAGER7);
        // CLSCTX_LOCAL_SERVER, REGCLS_SINGLEUSE: later consoles start their own
        // `-Embedding` process, which forwards to the running instance.
        let hr = register(
            &raw const class,
            ptr::from_ref(&FACTORY).cast_mut().cast(),
            4,
            0,
            &raw mut cookie,
        );
        if hr < 0 {
            uninitialize();
            return Err(hr.cast_unsigned());
        }
        let waited = WaitForSingleObject(arrived, timeout_ms);
        if waited == 0 {
            // The [out] pipe ends are marshaled after `establish` returns;
            // the caller's final Release follows the reply.
            WaitForSingleObject(released, 5000);
        }
        revoke(cookie);
        uninitialize();
        ARRIVED.store(ptr::null_mut(), Ordering::Release);
        RELEASED.store(ptr::null_mut(), Ordering::Release);
        CloseHandle(arrived);
        CloseHandle(released);
        let result = RESULT.swap(ptr::null_mut(), Ordering::AcqRel);
        if result.is_null() {
            return Err(1460);
        }
        Ok(*Box::from_raw(result))
    }
}
