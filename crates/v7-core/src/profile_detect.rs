//! Which shells are installed (ADR 0013, "Detection"). The rules follow
//! Windows Terminal's dynamic profile generators and VS Code's
//! `terminalProfiles.ts`, but read only what [`Probe`] offers: environment
//! variables, file existence, folder names and registry strings. Nothing is
//! started or loaded, so detection is cheap enough for the UI thread.
extern crate alloc;
use crate::profiles::{DefaultTheme, Detected, Directory, Icon, PROFILES_MAX, ThemeOrigin};
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;

/// At most this many folder names, registry subkeys or `PATH` entries are read.
pub const LISTING_MAX: usize = 64;
/// The first Windows 10 build whose `wsl.exe` takes `--cd` (WT's check).
const WSL_CD_BUILD: u32 = 19041;
/// The registry key WSL lists its distributions under.
const LXSS: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss";
/// The built-in theme a detected Ubuntu distribution gets by default when
/// no Windows Terminal fragment gives it one (ADR 0019).
pub const UBUNTU_THEME: &str = "Ubuntu";

/// What detection may read. The Windows implementation is in the platform
/// crate; tests use a table.
pub trait Probe {
    /// An environment variable, empty when unset.
    fn env(&self, name: &str) -> String;
    /// Whether this file exists on a local drive.
    fn file(&self, path: &str) -> bool;
    /// The names of the folders in `path`, at most [`LISTING_MAX`].
    fn folders(&self, path: &str) -> Vec<String>;
    /// A string value of an `HKLM\…` or `HKCU\…` key.
    fn registry(&self, key: &str, value: &str) -> Option<String>;
    /// The subkey names of a registry key, at most [`LISTING_MAX`].
    fn subkeys(&self, key: &str) -> Vec<String>;
    /// The Windows build number.
    fn build(&self) -> u32;
    /// The names of the files in `folder` ending in `extension` (lower
    /// case, with its dot), at most [`LISTING_MAX`].
    fn files(&self, folder: &str, extension: &str) -> Vec<String> {
        let _ = (folder, extension);
        Vec::new()
    }
    /// A local file's bytes, None when it is missing, unreadable or larger
    /// than `max`.
    fn read(&self, path: &str, max: usize) -> Option<Vec<u8>> {
        let _ = (path, max);
        None
    }
}

/// The installed Windows shells, Command Prompt first. With `all` false
/// (`v7-profile-detect = false`) only Command Prompt, the platform shell.
#[must_use]
pub fn windows(probe: &impl Probe, all: bool) -> Vec<Detected> {
    let system = system_root(probe);
    let mut found = Vec::with_capacity(16);
    let comspec = probe.env("COMSPEC");
    let cmd = if comspec.is_empty() {
        join(&system, r"System32\cmd.exe")
    } else {
        comspec
    };
    push(&mut found, "Command Prompt", quote(&cmd), Some(icon(&cmd)));
    if !all {
        return found;
    }
    let powershell = join(&system, r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if probe.file(&powershell) {
        push(
            &mut found,
            "Windows PowerShell",
            quote(&powershell),
            Some(icon(&powershell)),
        );
    }
    for (name, path) in powershell_core(probe) {
        push(&mut found, &name, quote(&path), Some(icon(&path)));
    }
    git_bash(probe, &mut found);
    nushell(probe, &mut found);
    msys2(probe, &mut found);
    cygwin(probe, &mut found);
    wsl(probe, &system, &mut found);
    found.truncate(PROFILES_MAX);
    found
}

fn push(found: &mut Vec<Detected>, name: &str, command: String, icon: Option<Icon>) {
    if found.iter().any(|f| f.name == name) {
        return;
    }
    found.push(Detected {
        name: name.into(),
        command,
        icon,
        directory: Directory::Inherit,
        ..Detected::default()
    });
}
fn system_root(probe: &impl Probe) -> String {
    let root = probe.env("SystemRoot");
    if root.is_empty() {
        String::from(r"C:\Windows")
    } else {
        root
    }
}
fn system_drive(probe: &impl Probe) -> String {
    let drive = probe.env("SystemDrive");
    if drive.is_empty() {
        String::from("C:")
    } else {
        drive
    }
}
/// `folder\name`, with one separator.
#[must_use]
pub fn join(folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches(['\\', '/']))
}
/// A path as a command line's program: quoted when it has a space.
fn quote(path: &str) -> String {
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        String::from(path)
    }
}
fn icon(path: &str) -> Icon {
    Icon {
        path: path.into(),
        index: 0,
    }
}
/// The first of `candidates` that exists.
fn first(probe: &impl Probe, candidates: &[String]) -> Option<String> {
    candidates.iter().find(|path| probe.file(path)).cloned()
}
/// `program` in a `PATH` folder, skipping network folders.
fn on_path(probe: &impl Probe, program: &str) -> Option<String> {
    let path = probe.env("PATH");
    path.split(';')
        .take(LISTING_MAX)
        .map(|folder| folder.trim().trim_matches('"'))
        .filter(|folder| !folder.is_empty() && !folder.starts_with(r"\\"))
        .map(|folder| join(folder, program))
        .find(|candidate| probe.file(candidate))
}

/// PowerShell 7 and later, best first, named as Windows Terminal names them
/// (`PowershellCoreProfileGenerator.cpp`).
#[must_use]
pub fn powershell_core(probe: &impl Probe) -> Vec<(String, String)> {
    let mut found: Vec<Pwsh> = Vec::with_capacity(8);
    let program_files = probe.env("ProgramFiles");
    traditional(probe, &program_files, 0, &mut found);
    traditional(probe, &probe.env("ProgramFiles(x86)"), WOW_X86, &mut found);
    let apps = join(&probe.env("LOCALAPPDATA"), r"Microsoft\WindowsApps");
    for (family, flags) in [
        ("Microsoft.PowerShellPreview_8wekyb3d8bbwe", STORE | PREVIEW),
        ("Microsoft.PowerShell_8wekyb3d8bbwe", STORE),
    ] {
        let path = join(&join(&apps, family), "pwsh.exe");
        if probe.file(&path) {
            found.push(Pwsh {
                major: 0,
                flags,
                path,
            });
        }
    }
    let profile = probe.env("USERPROFILE");
    for (folder, flags) in [(r".dotnet\tools", DOTNET), (r"scoop\shims", SCOOP)] {
        let path = join(&join(&profile, folder), "pwsh.exe");
        if probe.file(&path) {
            found.push(Pwsh {
                major: 0,
                flags,
                path,
            });
        }
    }
    // VS Code's fallback; `PATH` is searched only when nothing else is
    // found, since each folder costs a file check.
    if found.is_empty()
        && let Some(path) = on_path(probe, "pwsh.exe")
    {
        found.push(Pwsh {
            major: 0,
            flags: PATH,
            path,
        });
    }
    // Windows Terminal's order: highest version, then the fewest flags.
    crate::sort::by(&mut found, |a, b| {
        b.major
            .cmp(&a.major)
            .then(a.flags.cmp(&b.flags))
            .then(b.path.cmp(&a.path))
    });
    let mut named = Vec::with_capacity(found.len());
    for (index, pwsh) in found.into_iter().enumerate() {
        let name = if index == 0 {
            String::from("PowerShell")
        } else {
            pwsh.name()
        };
        if !named.iter().any(|(n, _): &(String, String)| *n == name) {
            named.push((name, pwsh.path));
        }
    }
    named
}
const STORE: u8 = 1;
const SCOOP: u8 = 2;
const DOTNET: u8 = 4;
const TRADITIONAL: u8 = 8;
const WOW_X86: u8 = 32;
const PREVIEW: u8 = 64;
/// Found only on `PATH` (VS Code's fallback), so its version is unknown.
const PATH: u8 = 128;
struct Pwsh {
    /// 0 when the version cannot be read from the path.
    major: u32,
    flags: u8,
    path: String,
}
impl Pwsh {
    fn name(&self) -> String {
        let mut name = String::from("PowerShell");
        let preview = self.flags & PREVIEW != 0;
        if self.flags & STORE != 0 {
            if preview {
                name.push_str(" Preview");
            }
            name.push_str(" (msix)");
        } else if self.flags & DOTNET != 0 {
            name.push_str(" (dotnet global)");
        } else if self.flags & SCOOP != 0 {
            name.push_str(" (scoop)");
        } else if self.flags & PATH != 0 {
            name.push_str(" (path)");
        } else {
            if self.major < 7 {
                name.push_str(" Core");
            }
            if self.major != 0 {
                let _ = write!(name, " {}", self.major);
            }
            if preview {
                name.push_str(" Preview");
            }
            if self.flags & WOW_X86 != 0 {
                name.push_str(" (x86)");
            }
        }
        name
    }
}
/// `ROOT\PowerShell\<version>\pwsh.exe`, the MSI layout.
fn traditional(probe: &impl Probe, root: &str, flags: u8, found: &mut Vec<Pwsh>) {
    if root.is_empty() {
        return;
    }
    let base = join(root, "PowerShell");
    for version in probe.folders(&base).iter().take(LISTING_MAX) {
        let digits = version
            .find(|c: char| !c.is_ascii_digit())
            .map_or(version.as_str(), |end| version.get(..end).unwrap_or(""));
        let Ok(major) = digits.parse::<u32>() else {
            continue;
        };
        let path = join(&join(&base, version), "pwsh.exe");
        if probe.file(&path) {
            let preview = if version.contains("-preview") {
                PREVIEW
            } else {
                0
            };
            found.push(Pwsh {
                major,
                flags: TRADITIONAL | flags | preview,
                path,
            });
        }
    }
}

/// Git for Windows' bash, where its installer or VS Code's list puts it.
fn git_bash(probe: &impl Probe, found: &mut Vec<Detected>) {
    let local = probe.env("LOCALAPPDATA");
    let profile = probe.env("USERPROFILE");
    let mut roots = Vec::with_capacity(6);
    if let Some(root) = probe.registry(r"HKLM\SOFTWARE\GitForWindows", "InstallPath") {
        roots.push(root);
    }
    roots.push(join(&probe.env("ProgramFiles"), "Git"));
    roots.push(join(&probe.env("ProgramFiles(x86)"), "Git"));
    roots.push(join(&local, r"Programs\Git"));
    roots.push(join(&profile, r"scoop\apps\git\current"));
    let installed = roots
        .iter()
        .any(|root| probe.file(&join(root, r"bin\bash.exe")));
    if !installed && let Some(git) = on_path(probe, "git.exe") {
        // `ROOT\cmd\git.exe`, the folder Git for Windows adds to PATH.
        if let Some(root) = git
            .rsplit_once('\\')
            .and_then(|(folder, _)| folder.rsplit_once('\\'))
            .map(|(root, _)| root)
        {
            roots.push(root.into());
        }
    }
    let Some(root) = roots
        .iter()
        .find(|root| probe.file(&join(root, r"bin\bash.exe")))
    else {
        return;
    };
    let bash = join(root, r"bin\bash.exe");
    let icon = first(
        probe,
        &[
            join(root, "git-bash.exe"),
            join(root, r"ucrt64\share\git\git-for-windows.ico"),
            join(root, r"mingw64\share\git\git-for-windows.ico"),
        ],
    )
    .unwrap_or_else(|| bash.clone());
    push(
        found,
        "Git Bash",
        format!("{} --login -i", quote(&bash)),
        Some(self::icon(&icon)),
    );
}

/// Nushell's MSI (per machine and per user), winget, cargo and scoop places.
fn nushell(probe: &impl Probe, found: &mut Vec<Detected>) {
    let local = probe.env("LOCALAPPDATA");
    let profile = probe.env("USERPROFILE");
    let candidates = [
        join(&probe.env("ProgramFiles"), r"nu\bin\nu.exe"),
        join(&local, r"Programs\nu\bin\nu.exe"),
        join(&local, r"Microsoft\WinGet\Links\nu.exe"),
        join(&profile, r".cargo\bin\nu.exe"),
        join(&profile, r"scoop\shims\nu.exe"),
    ];
    if let Some(nu) = first(probe, &candidates).or_else(|| on_path(probe, "nu.exe")) {
        push(found, "Nushell", quote(&nu), Some(icon(&nu)));
    }
}

/// MSYS2's UCRT64 environment through the launcher MSYS2 documents for
/// terminals, which keeps the starting directory.
fn msys2(probe: &impl Probe, found: &mut Vec<Detected>) {
    let roots = [
        String::from(r"C:\msys64"),
        join(&system_drive(probe), "msys64"),
    ];
    let Some(root) = roots
        .iter()
        .find(|root| probe.file(&join(root, "msys2_shell.cmd")))
    else {
        return;
    };
    let icon = first(probe, &[join(root, "ucrt64.ico"), join(root, "msys2.ico")]);
    push(
        found,
        "MSYS2",
        format!(
            "{} -defterm -here -no-start -ucrt64",
            quote(&join(root, "msys2_shell.cmd"))
        ),
        icon.map(|path| self::icon(&path)),
    );
}

/// Cygwin's login bash, as VS Code finds it.
fn cygwin(probe: &impl Probe, found: &mut Vec<Detected>) {
    let drive = system_drive(probe);
    let roots = [join(&drive, "cygwin64"), join(&drive, "cygwin")];
    let Some(root) = roots
        .iter()
        .find(|root| probe.file(&join(root, r"bin\bash.exe")))
    else {
        return;
    };
    let bash = join(root, r"bin\bash.exe");
    let icon = first(
        probe,
        &[join(root, "Cygwin-Terminal.ico"), join(root, "Cygwin.ico")],
    )
    .unwrap_or_else(|| bash.clone());
    push(
        found,
        "Cygwin",
        format!("{} --login -i", quote(&bash)),
        Some(self::icon(&icon)),
    );
}

/// WSL distributions from the registry, as Windows Terminal reads them
/// (`WslDistroGenerator.cpp`), without running `wsl.exe`.
fn wsl(probe: &impl Probe, system: &str, found: &mut Vec<Detected>) {
    let wsl = join(system, r"System32\wsl.exe");
    if !probe.file(&wsl) {
        return;
    }
    let cd = if probe.build() >= WSL_CD_BUILD {
        " --cd ~"
    } else {
        ""
    };
    for guid in probe.subkeys(LXSS).iter().take(LISTING_MAX) {
        if guid.len() != 38 || !guid.starts_with('{') || !guid.ends_with('}') {
            continue;
        }
        let key = join(LXSS, guid);
        let Some(name) = probe.registry(&key, "DistributionName") else {
            continue;
        };
        if name.is_empty()
            || name.contains(char::is_whitespace)
            || name.starts_with("docker-desktop")
            || name.starts_with("rancher-desktop")
        {
            continue;
        }
        // An `.ico` (WSL before 2.4); 2.4's Start menu `.lnk` is no icon,
        // but it keeps the distribution's icon beside its disk.
        let ico = |path: &String| {
            path.rsplit_once('.').is_some_and(|(_, e)| {
                ["ico", "exe", "dll"]
                    .iter()
                    .any(|x| e.eq_ignore_ascii_case(x))
            }) && probe.file(path)
        };
        let icon = probe
            .registry(&key, "ShortcutPath")
            .filter(ico)
            .or_else(|| {
                probe
                    .registry(&key, "BasePath")
                    .map(|base| join(&base, "shortcut.ico"))
                    .filter(ico)
            })
            .unwrap_or_else(|| wsl.clone());
        push(
            found,
            &name,
            format!("{} -d {name}{cd}", quote(&wsl)),
            Some(self::icon(&icon)),
        );
        // Ubuntu's colours, as its package's Windows Terminal fragment
        // gives them, for an install without that fragment (ADR 0019).
        if name
            .get(..6)
            .is_some_and(|s| s.eq_ignore_ascii_case("ubuntu"))
            && let Some(last) = found.last_mut().filter(|d| d.name == name)
        {
            last.theme = Some(DefaultTheme {
                theme: UBUNTU_THEME.into(),
                origin: ThemeOrigin::Distribution,
            });
        }
    }
}

/// Login shells listed in `/etc/shells`, as VS Code reads them: absolute
/// paths, not `nologin` or `false`, named by file name, or by full path
/// when two share a name. For the Linux and macOS ports.
#[must_use]
pub fn unix(etc_shells: &str) -> Vec<Detected> {
    let paths: Vec<&str> = etc_shells
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .filter(|line| {
            let name = line.rsplit('/').next().unwrap_or(line);
            name != "nologin" && name != "false"
        })
        .take(LISTING_MAX)
        .collect();
    let mut found = Vec::with_capacity(paths.len());
    for (index, path) in paths.iter().enumerate() {
        let name = path.rsplit('/').next().unwrap_or(path);
        let shared = paths
            .iter()
            .enumerate()
            .any(|(other, p)| other != index && p != path && p.rsplit('/').next() == Some(name));
        if found.iter().any(|d: &Detected| d.command == *path) {
            continue;
        }
        found.push(Detected {
            name: if shared { (*path).into() } else { name.into() },
            command: (*path).into(),
            ..Detected::default()
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    /// A table of what exists on a pretend system.
    #[derive(Default)]
    struct Table {
        env: Vec<(&'static str, &'static str)>,
        files: Vec<&'static str>,
        folders: Vec<(&'static str, Vec<&'static str>)>,
        registry: Vec<(String, &'static str, &'static str)>,
        subkeys: Vec<(&'static str, Vec<&'static str>)>,
        build: u32,
    }
    impl Probe for Table {
        fn env(&self, name: &str) -> String {
            self.env
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map_or_else(String::new, |(_, v)| (*v).into())
        }
        fn file(&self, path: &str) -> bool {
            self.files.iter().any(|f| f.eq_ignore_ascii_case(path))
        }
        fn folders(&self, path: &str) -> Vec<String> {
            self.folders
                .iter()
                .find(|(p, _)| p.eq_ignore_ascii_case(path))
                .map_or_else(Vec::new, |(_, names)| {
                    names.iter().map(|n| (*n).into()).collect()
                })
        }
        fn registry(&self, key: &str, value: &str) -> Option<String> {
            self.registry
                .iter()
                .find(|(k, v, _)| k.eq_ignore_ascii_case(key) && *v == value)
                .map(|(_, _, data)| (*data).into())
        }
        fn subkeys(&self, key: &str) -> Vec<String> {
            self.subkeys
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map_or_else(Vec::new, |(_, names)| {
                    names.iter().map(|n| (*n).into()).collect()
                })
        }
        fn build(&self) -> u32 {
            self.build
        }
    }
    fn base() -> Table {
        Table {
            env: vec![
                ("SystemRoot", r"C:\Windows"),
                ("SystemDrive", "C:"),
                ("COMSPEC", r"C:\Windows\system32\cmd.exe"),
                ("ProgramFiles", r"C:\Program Files"),
                ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
                ("LOCALAPPDATA", r"C:\Users\me\AppData\Local"),
                ("USERPROFILE", r"C:\Users\me"),
                (
                    "PATH",
                    r"C:\Windows\system32;\\server\tools;C:\v7\apps7\pwsh7\",
                ),
            ],
            files: vec![r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"],
            build: 7601,
            ..Table::default()
        }
    }
    fn names(found: &[Detected]) -> Vec<&str> {
        found.iter().map(|d| d.name.as_str()).collect()
    }

    #[test]
    fn windows_7_has_command_prompt_and_windows_powershell() {
        let found = windows(&base(), true);
        assert_eq!(names(&found), ["Command Prompt", "Windows PowerShell"]);
        assert_eq!(found[0].command, r"C:\Windows\system32\cmd.exe");
        assert_eq!(
            found[1].icon.as_ref().unwrap().path,
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
        );
        // Detection off keeps only the platform shell.
        assert_eq!(names(&windows(&base(), false)), ["Command Prompt"]);
        // Without COMSPEC, the system's cmd.exe.
        let mut bare = base();
        bare.env.retain(|(n, _)| *n != "COMSPEC");
        assert_eq!(
            windows(&bare, false)[0].command,
            r"C:\Windows\System32\cmd.exe"
        );
    }

    #[test]
    fn powershell_7_is_found_and_named_as_windows_terminal_does() {
        let mut t = base();
        t.folders.push((
            r"C:\Program Files\PowerShell",
            vec!["7", "7-preview", "Modules", "6"],
        ));
        t.folders
            .push((r"C:\Program Files (x86)\PowerShell", vec!["7"]));
        t.files.extend([
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            r"C:\Program Files\PowerShell\7-preview\pwsh.exe",
            r"C:\Program Files\PowerShell\6\pwsh.exe",
            r"C:\Program Files (x86)\PowerShell\7\pwsh.exe",
            r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\Microsoft.PowerShell_8wekyb3d8bbwe\pwsh.exe",
            r"C:\Users\me\scoop\shims\pwsh.exe",
            r"C:\v7\apps7\pwsh7\pwsh.exe",
        ]);
        let pwsh: Vec<String> = powershell_core(&t).into_iter().map(|(n, _)| n).collect();
        assert_eq!(
            pwsh,
            [
                "PowerShell",
                "PowerShell 7 (x86)",
                "PowerShell 7 Preview",
                "PowerShell Core 6",
                "PowerShell (msix)",
                "PowerShell (scoop)",
            ]
        );
        // `PATH` is the fallback when no install is found elsewhere.
        let mut only = base();
        only.files.push(r"C:\v7\apps7\pwsh7\pwsh.exe");
        assert_eq!(
            powershell_core(&only),
            [(
                String::from("PowerShell"),
                String::from(r"C:\v7\apps7\pwsh7\pwsh.exe")
            )]
        );
        let found = windows(&t, true);
        let pwsh = found.iter().find(|d| d.name == "PowerShell").unwrap();
        assert_eq!(pwsh.command, r#""C:\Program Files\PowerShell\7\pwsh.exe""#);
    }

    /// Git, Nushell, MSYS2, Cygwin and three WSL distributions.
    fn installed() -> Table {
        let mut t = base();
        t.build = 19045;
        t.registry.push((
            r"HKLM\SOFTWARE\GitForWindows".into(),
            "InstallPath",
            r"C:\Program Files\Git",
        ));
        t.files.extend([
            r"C:\Program Files\Git\bin\bash.exe",
            r"C:\Program Files\Git\git-bash.exe",
            r"C:\Program Files\nu\bin\nu.exe",
            r"C:\msys64\msys2_shell.cmd",
            r"C:\msys64\msys2.ico",
            r"C:\cygwin64\bin\bash.exe",
            r"C:\Windows\System32\wsl.exe",
            r"C:\wsl\Ubuntu\shortcut.ico",
        ]);
        t.subkeys.push((
            LXSS,
            vec![
                "{11111111-1111-1111-1111-111111111111}",
                "{22222222-2222-2222-2222-222222222222}",
                "{33333333-3333-3333-3333-333333333333}",
                "AppxInstallerCache",
            ],
        ));
        let key = |g: &str| join(LXSS, g);
        t.registry.extend([
            (
                key("{11111111-1111-1111-1111-111111111111}"),
                "DistributionName",
                "Ubuntu",
            ),
            (
                key("{11111111-1111-1111-1111-111111111111}"),
                "ShortcutPath",
                r"C:\wsl\Ubuntu\shortcut.ico",
            ),
            (
                key("{22222222-2222-2222-2222-222222222222}"),
                "DistributionName",
                "docker-desktop",
            ),
            (
                key("{33333333-3333-3333-3333-333333333333}"),
                "DistributionName",
                "Debian",
            ),
        ]);
        t
    }

    #[test]
    fn git_nushell_msys2_cygwin_and_wsl() {
        let mut t = installed();
        let found = windows(&t, true);
        assert_eq!(
            names(&found),
            [
                "Command Prompt",
                "Windows PowerShell",
                "Git Bash",
                "Nushell",
                "MSYS2",
                "Cygwin",
                "Ubuntu",
                "Debian"
            ]
        );
        // Ubuntu has Voyager7's Ubuntu theme by default (ADR 0019); Debian none.
        let theme = |name: &str| {
            found
                .iter()
                .find(|d| d.name == name)
                .and_then(|d| d.theme.as_ref())
                .map(|t| t.theme.clone())
        };
        assert_eq!(theme("Ubuntu").as_deref(), Some(UBUNTU_THEME));
        assert_eq!(theme("Debian"), None);
        // WSL 2.4 names a Start menu shortcut, which is no icon; the
        // distribution's own icon is beside its disk.
        let key = join(LXSS, "{33333333-3333-3333-3333-333333333333}");
        t.registry.push((
            key.clone(),
            "ShortcutPath",
            r"C:\Users\me\Start Menu\Debian.lnk",
        ));
        t.registry
            .push((key, "BasePath", r"C:\Users\me\AppData\Local\wsl\{3}"));
        t.files.push(r"C:\Users\me\Start Menu\Debian.lnk");
        let debian = |t: &Table| {
            windows(t, true)
                .into_iter()
                .find(|d| d.name == "Debian")
                .and_then(|d| d.icon)
                .map(|i| i.path)
        };
        assert_eq!(debian(&t).as_deref(), Some(r"C:\Windows\System32\wsl.exe"));
        t.files
            .push(r"C:\Users\me\AppData\Local\wsl\{3}\shortcut.ico");
        assert_eq!(
            debian(&t).as_deref(),
            Some(r"C:\Users\me\AppData\Local\wsl\{3}\shortcut.ico")
        );
        // Before build 19041 wsl.exe has no --cd.
        t.build = 18363;
        let old = windows(&t, true);
        assert_eq!(
            old.iter().find(|d| d.name == "Debian").unwrap().command,
            r"C:\Windows\System32\wsl.exe -d Debian"
        );
    }

    #[test]
    fn commands_and_icons_of_installed_shells() {
        let found = windows(&installed(), true);
        let get = |name: &str| found.iter().find(|d| d.name == name).unwrap();
        assert_eq!(
            get("Git Bash").command,
            r#""C:\Program Files\Git\bin\bash.exe" --login -i"#
        );
        assert_eq!(
            get("Git Bash").icon.as_ref().unwrap().path,
            r"C:\Program Files\Git\git-bash.exe"
        );
        assert_eq!(
            get("Nushell").command,
            r#""C:\Program Files\nu\bin\nu.exe""#
        );
        assert_eq!(
            get("MSYS2").command,
            r"C:\msys64\msys2_shell.cmd -defterm -here -no-start -ucrt64"
        );
        assert_eq!(
            get("MSYS2").icon.as_ref().unwrap().path,
            r"C:\msys64\msys2.ico"
        );
        assert_eq!(
            get("Cygwin").icon.as_ref().unwrap().path,
            r"C:\cygwin64\bin\bash.exe"
        );
        assert_eq!(
            get("Ubuntu").command,
            r"C:\Windows\System32\wsl.exe -d Ubuntu --cd ~"
        );
        assert_eq!(
            get("Ubuntu").icon.as_ref().unwrap().path,
            r"C:\wsl\Ubuntu\shortcut.ico"
        );
        assert_eq!(
            get("Debian").icon.as_ref().unwrap().path,
            r"C:\Windows\System32\wsl.exe"
        );
    }

    #[test]
    fn git_and_nushell_on_path() {
        let mut t = base();
        t.env.retain(|(n, _)| *n != "PATH");
        t.env.push(("PATH", r"C:\tools\Git\cmd;C:\tools\nu"));
        t.files.extend([
            r"C:\tools\Git\cmd\git.exe",
            r"C:\tools\Git\bin\bash.exe",
            r"C:\tools\nu\nu.exe",
        ]);
        let found = windows(&t, true);
        assert_eq!(
            names(&found),
            [
                "Command Prompt",
                "Windows PowerShell",
                "Git Bash",
                "Nushell"
            ]
        );
        assert_eq!(found[3].command, r"C:\tools\nu\nu.exe");
    }

    #[test]
    fn etc_shells() {
        let found = unix(
            "# comment\n/bin/sh\n/bin/bash\n/usr/bin/bash\n/usr/bin/fish\n/usr/sbin/nologin\n/bin/false\nrelative\n/usr/bin/fish\n",
        );
        let named: Vec<(&str, &str)> = found
            .iter()
            .map(|d| (d.name.as_str(), d.command.as_str()))
            .collect();
        assert_eq!(
            named,
            [
                ("sh", "/bin/sh"),
                ("/bin/bash", "/bin/bash"),
                ("/usr/bin/bash", "/usr/bin/bash"),
                ("fish", "/usr/bin/fish"),
            ]
        );
    }
}
