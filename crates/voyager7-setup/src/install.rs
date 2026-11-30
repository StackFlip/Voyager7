use crate::{
    registry,
    util::{self, wide},
};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use voyager7_setup::{payload, records};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING, RemoveDirectoryW},
};
#[cfg(feature = "decode")]
const MAX_PAYLOAD: usize = 32 * 1024 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    CurrentUser,
    AllUsers,
}
impl Scope {
    pub fn other(self) -> Self {
        if self == Self::AllUsers {
            Self::CurrentUser
        } else {
            Self::AllUsers
        }
    }
    pub fn default_directory(self) -> String {
        if self == Self::AllUsers {
            format!(
                "{}\\{}",
                util::env("ProgramW6432"),
                registry::PRODUCT_FOLDER
            )
        } else {
            format!(
                "{}\\Programs\\{}",
                util::env("LOCALAPPDATA"),
                registry::PRODUCT_FOLDER
            )
        }
    }
}
#[derive(Clone, Debug)]
pub struct Options {
    pub directory: String,
    pub scope: Scope,
    pub choices: [bool; voyager7_setup::CHOICES],
    pub settings: bool,
    pub cleanup_parent: u32,
}
impl Options {
    pub fn load(args: &[String]) -> Self {
        let own = util::own_path();
        let uninstall = own.to_ascii_lowercase().ends_with("\\uninstall.exe");
        let scope = if args.iter().any(|a| a == "/ALLUSERS")
            || (uninstall
                && voyager7_setup::same_directory(
                    &registry::read(Scope::AllUsers, registry::KEY, "InstallLocation"),
                    own.rsplit_once('\\').map_or("", |(dir, _)| dir),
                )) {
            Scope::AllUsers
        } else {
            Scope::CurrentUser
        };
        let previous = registry::read(scope, registry::KEY, "InstallLocation");
        let saved = registry::read(scope, registry::KEY, "Choices");
        let mut result = Self {
            scope,
            cleanup_parent: args
                .iter()
                .find_map(|a| a.strip_prefix("/waitpid="))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            directory: if previous.is_empty() {
                scope.default_directory()
            } else {
                previous
            },
            choices: voyager7_setup::choices(&saved, args),
            settings: args.iter().any(|a| a == "/settings"),
        };
        result.directory = voyager7_setup::operation_directory(
            &own,
            &result.directory,
            args.iter()
                .filter_map(|a| a.strip_prefix("/D="))
                .next_back(),
        )
        .to_string();
        if let Some(choice) = result.choices.get_mut(4) {
            *choice &= util::modern_console();
        }
        result
    }
}
/// `progress` receives install completion percentages; uninstall reports none.
pub fn execute(
    options: &Options,
    uninstall: bool,
    progress: &mut dyn FnMut(u32),
) -> Result<(), u32> {
    let path = &options.directory;
    validate(path)?;
    if !uninstall
        && !registry::read(options.scope.other(), registry::KEY, "InstallLocation").is_empty()
    {
        return Err(1638);
    }
    if options.scope == Scope::AllUsers && !util::elevated()? {
        return util::run_elevated(options);
    }
    let _lock = util::SetupLock::acquire()?;
    if !uninstall
        && !registry::read(options.scope.other(), registry::KEY, "InstallLocation").is_empty()
    {
        return Err(1638);
    }
    if !uninstall && options.scope == Scope::AllUsers {
        registry::check_user_installs()?;
    }
    // The default-terminal watcher runs voyager7.exe from this directory
    // (ADR 0015): stop it for the files to be replaced, start it after.
    let watching = v7_platform_windows::defterm_hook::pause(path);
    let result = unlocked(path).and_then(|()| {
        if uninstall {
            remove(options)
        } else {
            replace(options, progress)
        }
    });
    if watching && !uninstall {
        v7_platform_windows::defterm_hook::resume();
    }
    result
}
fn replace(options: &Options, progress: &mut dyn FnMut(u32)) -> Result<(), u32> {
    let path = &options.directory;
    let own = util::own_path();
    let bytes = v7_platform_windows::read_file(&own)?;
    let (stub, compressed) = payload(&bytes)?;
    let data = decode(compressed)?;
    // Validate every record before changing the destination.
    records(&data, |_, _, _| Ok(()))?;
    progress(10);
    util::mkdir(path)?;
    util::mkdir(&format!("{path}\\fonts"))?;
    let mut installed_bytes = stub.len();
    let mut visited = 0;
    records(&data, |name, category, content| {
        visited += content.len();
        progress(10 + u32::try_from(visited * 80 / data.len().max(1)).unwrap_or(80));
        if voyager7_setup::installs(category, &options.choices) {
            v7_platform_windows::write_file(&format!("{path}\\{name}"), content)?;
            installed_bytes += content.len();
        } else {
            util::delete(&format!("{path}\\{name}"));
        }
        Ok(())
    })?;
    // ANAKRON now ships in fonts\ with its own notice; drop the old copy.
    util::delete(&format!("{path}\\{RETIRED_ANAKRON_NOTICE}"));
    // Symbols Nerd Font replaced the Cascadia Mono NF component.
    for name in RETIRED_NERD_FONT {
        util::delete(&format!("{path}\\{name}"));
    }
    write_uninstaller(path, stub)?;
    shortcut(
        options.scope,
        path,
        options.choices.get(2).copied().unwrap_or(false),
    )?;
    registry::path(
        options.scope,
        path,
        options.choices.get(3).copied().unwrap_or(false),
    )?;
    registry::context_menu(
        options.scope,
        path,
        options
            .choices
            .get(voyager7_setup::CONTEXT_MENU)
            .copied()
            .unwrap_or(false),
    )?;
    progress(95);
    register(options, installed_bytes)?;
    refresh_icons(path);
    progress(100);
    Ok(())
}
/// The uninstaller is this stub with its icon groups swapped: the remove badge.
fn write_uninstaller(directory: &str, stub: &[u8]) -> Result<(), u32> {
    let mut uninstaller = stub.to_vec();
    if voyager7_setup::swap_icon_groups(&mut uninstaller).is_err() {
        uninstaller = stub.to_vec();
    }
    v7_platform_windows::write_file(&format!("{directory}\\uninstall.exe"), &uninstaller)
}
/// An upgrade rewrites the executables in place. Tell the shell about each one, so
/// open Explorer views re-read their icons. (Explorer on Windows 7 and 10 already
/// re-reads them by itself; the Windows 10 Start search keeps its own per-path
/// cache, which neither this nor `SHCNE_ASSOCCHANGED` refreshes: see docs/history/w58-2026-11-08.txt.)
fn refresh_icons(directory: &str) {
    use windows_sys::Win32::UI::Shell::{SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify};
    for name in ["voyager7.exe", "uninstall.exe"] {
        let file = wide(&format!("{directory}\\{name}"));
        // SAFETY: The terminated path outlives this synchronous notification.
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEITEM.cast_signed(),
                SHCNF_PATHW,
                file.as_ptr().cast(),
                core::ptr::null(),
            );
        }
    }
}
fn unlocked(directory: &str) -> Result<(), u32> {
    let target = format!("{directory}\\voyager7.exe");
    // SAFETY: Open only the installed executable, with no write sharing.
    let handle = unsafe {
        CreateFileW(
            wide(&target).as_ptr(),
            GENERIC_WRITE,
            0,
            core::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            core::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        // SAFETY: Capture the immediately preceding failure.
        let code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
        return if code == 2 || code == 3 {
            Ok(())
        } else {
            Err(code)
        };
    }
    unsafe {
        CloseHandle(handle);
    }
    Ok(())
}
fn register(options: &Options, bytes: usize) -> Result<(), u32> {
    let path = &options.directory;
    let command = format!("\"{path}\\uninstall.exe\"");
    for (name, value) in [
        ("DisplayName", "Voyager7"),
        ("DisplayVersion", env!("CARGO_PKG_VERSION")),
        ("Publisher", "Voyager7 contributors"),
        ("InstallLocation", path),
        ("DisplayIcon", &format!("{path}\\voyager7.exe")),
        ("UninstallString", &command),
        ("QuietUninstallString", &format!("{command} /S")),
    ] {
        registry::write(options.scope, registry::KEY, name, value)?;
    }
    let choices: String = options
        .choices
        .iter()
        .map(|b| if *b { '1' } else { '0' })
        .collect();
    registry::write(options.scope, registry::KEY, "Choices", &choices)?;
    registry::number(
        options.scope,
        "EstimatedSize",
        u32::try_from(bytes.div_ceil(1024)).map_err(|_| 13_u32)?,
    )?;
    registry::number(options.scope, "NoModify", 1)?;
    registry::number(options.scope, "NoRepair", 1)
}
fn shortcut(scope: Scope, directory: &str, enabled: bool) -> Result<(), u32> {
    let programs = format!(
        "{}\\Microsoft\\Windows\\Start Menu\\Programs",
        util::env(if scope == Scope::AllUsers {
            "ProgramData"
        } else {
            "APPDATA"
        })
    );
    // Clean both historical layouts on upgrade, disable and uninstall.
    let flat = format!("{programs}\\{}.lnk", registry::PRODUCT_FOLDER);
    util::delete(&flat);
    let folder = format!("{programs}\\{}", registry::PRODUCT_FOLDER);
    let launcher = format!("{folder}\\Voyager7.lnk");
    let uninstaller = format!("{folder}\\Uninstall Voyager7.lnk");
    util::delete(&launcher);
    util::delete(&uninstaller);
    // SAFETY: Remove only the empty managed folder; preserve foreign files.
    unsafe {
        RemoveDirectoryW(wide(&folder).as_ptr());
    }
    if !enabled {
        return Ok(());
    }
    if util::flat_start_menu() {
        util::mkdir(&programs)?;
        return crate::shortcut::save(&format!("{directory}\\voyager7.exe"), &flat);
    }
    util::mkdir(&folder)?;
    crate::shortcut::save(&format!("{directory}\\voyager7.exe"), &launcher)?;
    // The installed stub recognizes its uninstall.exe filename; no args needed.
    crate::shortcut::save(&format!("{directory}\\uninstall.exe"), &uninstaller)
}
/// Where builds that embedded ANAKRON put its notice (the install root).
const RETIRED_ANAKRON_NOTICE: &str = "ANAKRON-OFL.txt";
/// The Nerd Font component's files before Symbols Nerd Font replaced it.
const RETIRED_NERD_FONT: [&str; 2] = [
    "fonts\\CascadiaMonoNF.ttf",
    "fonts\\CascadiaMonoNF-LICENSE.txt",
];
fn remove(options: &Options) -> Result<(), u32> {
    let path = &options.directory;
    // Recheck under the setup lock, including after elevation. A moved/copied
    // uninstaller owns its files, but not another directory's integration.
    let registered = voyager7_setup::same_directory(
        &registry::read(options.scope, registry::KEY, "InstallLocation"),
        path,
    );
    if registered {
        registry::path(options.scope, path, false)?;
        shortcut(options.scope, path, false)?;
        registry::context_menu(options.scope, path, false)?;
        // The taskbar jump list's links run this voyager7.exe. Explorer keeps
        // one list per user: this deletes the uninstalling user's (with UAC,
        // the account that elevated); a later Voyager7 start writes it again.
        let _ = v7_platform_windows::jump_list::delete();
    }
    // Voyager7 as the default terminal (ADR 0014): give the choice back.
    v7_platform_windows::defterm::uninstall(path);
    // The hook in Explorer where Windows has no delegation (ADR 0015).
    v7_platform_windows::defterm_hook::uninstall(path);
    for name in [
        "voyager7.exe",
        "voyager7.com",
        "conpty.dll",
        "v7-hook.dll",
        "v7-defterm.dll",
        "OpenConsole.exe",
        "OpenConsoleProxy.dll",
        "Microsoft-ConPTY-MIT.txt",
        RETIRED_ANAKRON_NOTICE,
        "LICENSE",
        "NOTICE",
        "fonts\\CascadiaMono.ttf",
        "fonts\\SymbolsNerdFont-Regular.ttf",
        "fonts\\SymbolsNerdFont-LICENSE.txt",
        "fonts\\anakron-8x12.v7bf.z",
        "fonts\\ANAKRON-OFL.txt",
        "fonts\\NotoColorEmoji.ttf",
        "fonts\\NotoEmoji-Regular.ttf",
        "fonts\\LICENSE",
        "fonts\\NotoEmoji-OFL.txt",
        "fonts\\NotoEmoji-Mono-OFL.txt",
    ]
    .into_iter()
    .chain(RETIRED_NERD_FONT)
    {
        util::delete(&format!("{path}\\{name}"));
    }
    unsafe {
        RemoveDirectoryW(wide(&format!("{path}\\fonts")).as_ptr());
    }
    if options.settings && registered {
        for name in ["config", "config.ghostty"] {
            util::delete(&format!("{}\\Voyager7\\{name}", util::env("APPDATA")));
        }
        unsafe {
            RemoveDirectoryW(wide(&format!("{}\\Voyager7", util::env("APPDATA"))).as_ptr());
        }
    }
    if registered {
        registry::remove(options.scope);
    }
    schedule_removal(path, options.cleanup_parent)
}
fn validate(path: &str) -> Result<(), u32> {
    if voyager7_setup::destination_valid(path) {
        Ok(())
    } else {
        Err(87)
    }
}
fn schedule_removal(path: &str, parent: u32) -> Result<(), u32> {
    // A tiny copy waits for this process, including an interactive Finish state.
    let pid = if parent == 0 {
        unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() }
    } else {
        parent
    };
    let temporary = format!("{}\\Voyager7-cleanup-{pid}.exe", util::env("TEMP"));
    validate(&temporary)?;
    v7_platform_windows::write_file(
        &temporary,
        &v7_platform_windows::read_file(&util::own_path())?,
    )?;
    // A trailing backslash would escape the generated argument's closing quote.
    let directory = path.trim_end_matches('\\');
    spawn_cleanup(&format!(
        "\"{temporary}\" /cleanup={pid} \"/D={directory}\""
    ))
}
pub fn cleanup(path: &str, pid: u32) -> Result<(), u32> {
    use windows_sys::Win32::System::Threading::{
        INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    validate(path)?;
    // SAFETY: Wait only on the parent uninstaller's process handle; no input or
    // process termination occurs. The explicit wait owns this worker's lifetime.
    unsafe {
        let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !parent.is_null() {
            WaitForSingleObject(parent, INFINITE);
            CloseHandle(parent);
        }
        util::delete(&format!("{path}\\uninstall.exe"));
        RemoveDirectoryW(wide(path).as_ptr());
    }
    let own = util::own_path();
    validate(&own)?;
    // This worker exits immediately; the shell only deletes its temporary image.
    spawn_cleanup(&format!(
        "\"{}\\System32\\cmd.exe\" /d /v:off /c ping -n 3 127.0.0.1 >nul & del /q \"{own}\"",
        util::env("SystemRoot")
    ))
}

fn spawn_cleanup(command: &str) -> Result<(), u32> {
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    let mut line = wide(command);
    // SAFETY: C output structs permit zero initialization.
    let mut startup: STARTUPINFOW = unsafe { core::mem::zeroed() };
    startup.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).map_err(|_| 87_u32)?;
    let mut process: PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    // SAFETY: Mutable command line is terminated; all other pointers are valid.
    if unsafe {
        CreateProcessW(
            core::ptr::null(),
            line.as_mut_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            0,
            CREATE_NO_WINDOW,
            core::ptr::null(),
            core::ptr::null(),
            &raw const startup,
            &raw mut process,
        )
    } == 0
    {
        return Err(1);
    }
    unsafe {
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
    }
    Ok(())
}

#[cfg(feature = "decode")]
pub fn decode(bytes: &[u8]) -> Result<Vec<u8>, u32> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, MAX_PAYLOAD).map_err(|_| 13)
}
#[cfg(not(feature = "decode"))]
pub fn decode(bytes: &[u8]) -> Result<Vec<u8>, u32> {
    // Measurement build: retain the install path without linking inflate.
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(13);
    }
    Ok(Vec::from(bytes))
}
