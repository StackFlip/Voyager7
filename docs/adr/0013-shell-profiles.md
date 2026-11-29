---
status: proposed
date: 2026-11-29
owner-approved: false
---

# Shell profiles

A **Profile** is a named way to start a Surface: a command line plus the
settings that go with it (starting directory, icon, tab title, tab colour,
elevation). On Windows several shells are usually installed side by side, so
Voyager7 offers them the way Windows Terminal and VS Code do: a ▾ button
beside + lists the profiles, Ctrl+Shift+1…9 open them, the palette and the
terminal context menu can open a tab or split with any of them, and the
Settings window edits them. Ghostty has no profiles; everything here is a
Voyager7 extension under ADR 0009's `v7-` namespace, and every Ghostty
configuration keeps its meaning.

## Enabling

`v7-profiles = true|false` turns the feature on. The default is `true` on
Windows and `false` on Linux and macOS (owner decision 2026-11-29); an empty
value resets to the platform default. When it is false there is no ▾ button,
no profile menus or palette entries, the `v7_*_profile` actions are not
performable (so Ctrl+Shift+1…9 reach the program), and every new Surface runs
Ghostty's `command`, else the platform shell, exactly as without this ADR.

## Configuration syntax

Ghostty's format has no sections, so a profile is spread over repeatable keys
whose value is `NAME=VALUE`, the way Ghostty's `palette = N=COLOR` names its
index. The first `=` separates the profile name from the value; both are
trimmed, and one pair of surrounding quotes is removed from the value. A
profile name cannot contain `=`. Names match without regard to case.

```
v7-profile-command = Work = pwsh.exe -NoLogo
v7-profile-working-directory = Work = D:\work
v7-profile-icon = Work = C:\Program Files\PowerShell\7\pwsh.exe
v7-profile-tab-color = Work = #2d6cdf
v7-profile-hidden = Cygwin = true
v7-default-profile = Work
```

| Key | Value | Default |
| --- | --- | --- |
| `v7-profile-command` | Command line, run as Ghostty's `command` is (below). Naming a new profile creates it. | detected, else none |
| `v7-profile-name` | Name shown in menus and tabs (renames a detected profile). | the profile name |
| `v7-profile-working-directory` | `home`, `inherit`, or a path (`~/`, `%VAR%` expanded). | unset |
| `v7-profile-icon` | `.ico`, `.exe` or `.dll` path, optionally `,INDEX`. | detected, else the executable's icon |
| `v7-profile-title` | Fixed tab title, with Ghostty's `title` semantics for that Surface. | unset |
| `v7-profile-tab-color` | A Ghostty colour. | unset |
| `v7-profile-elevate` | `true\|false`: run as Administrator. | false |
| `v7-profile-hidden` | `true\|false`: keep it out of menus. | false |

The last value for a name and key wins, so includes and CLI overrides work as
for any other key (`--v7-profile-title=Work=Build`). An empty value after the
name (`Work =`) resets that one field; an entry with no `=` in the value is an
invalid value with the usual one-line diagnostic. A profile that only exists
through keys other than `v7-profile-command` and does not name a detected
profile has no command and is reported once as invalid. At most 64 profiles
are kept (`PROFILES_MAX`); more are diagnosed and ignored.

Global keys:

| Key | Value | Default |
| --- | --- | --- |
| `v7-profiles` | `true\|false` | `true` on Windows, `false` elsewhere |
| `v7-profile-detect` | `true\|false`: add installed shells. | `true` |
| `v7-default-profile` | A profile name. | see below |

**Unset directory** is the WT "Use parent process directory" checkbox:
Voyager7's usual rules apply (`tab-`, `window-` and
`split-inherit-working-directory` take the focused terminal's directory, else
the directory Voyager7 was started in, as Ghostty's `working-directory =
inherit`). `inherit` means the same. A set path or `home` wins over
inheritance, as a WT profile's starting directory does.

## Ghostty's `command` and `initial-command`

Both are now implemented with Ghostty's meaning; neither is a profile key.

- `command` (also `--command=` on the CLI) is the command for every new
  Surface. When it is set, Voyager7 adds a profile for it, named after the
  program (`nu` for `command = nu --login`), first in the list, and it is the
  default profile unless `v7-default-profile` names another. Without
  profiles it is simply the command.
- `initial-command` and `-e` run only for the first Surface Voyager7 creates
  (Ghostty semantics). Before this ADR Voyager7 used `-e` for every later tab
  as well; that deviation is removed. A `+new-window`/`+new-tab` request's own
  `--command=`/`-e` still applies to the Surface it creates.
- Ghostty's `direct:` prefix is accepted and removed (CreateProcess never goes
  through a shell). `shell:` runs the rest through `%COMSPEC% /c`.

The launch option `--v7-profile=NAME` (CLI, `+new-window`, `+new-tab`)
starts the first Surface with that profile. `--command=`, `-e`,
`--working-directory=` and `--title=` given with it win over the profile's own
values. It is a launch option like `--title=`, not a config key.

## Default profile

`v7-default-profile` names the profile used by +, Ctrl+Shift+T (`new_tab`),
`new_window`, `new_split` and Voyager7's first window. Without it, the
`command` profile if `command` is set, else **Command Prompt** (`%COMSPEC%`),
which is what Voyager7 ran before profiles. A name that matches no visible
profile is diagnosed and the fallback is used. The Settings window's Default
profile choice is the only Startup-page item in this change.

## Detection

Detection reads only the file system and the registry: no process is started,
nothing is loaded, and no network share is touched. It runs once, the first
time profiles are needed (normally the first open of a menu, or startup when
the default profile is a detected one), and again on configuration reload.
On the Windows 7 VM it costs well under a millisecond (measured in NOTES).

| Profile | Found at | Command | Icon |
| --- | --- | --- | --- |
| Command Prompt | `%COMSPEC%`, else `%SystemRoot%\System32\cmd.exe` | as found | cmd.exe |
| Windows PowerShell | `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` | as found | powershell.exe |
| PowerShell (7+) | `%ProgramFiles%\PowerShell\<N>\`, `%ProgramFiles(x86)%\PowerShell\<N>\` (x86), `%LOCALAPPDATA%\Microsoft\WindowsApps\Microsoft.PowerShell[Preview]_8wekyb3d8bbwe\` (msix), `%USERPROFILE%\.dotnet\tools`, `%USERPROFILE%\scoop\shims`, then `PATH` | `"…\pwsh.exe"` | pwsh.exe |
| Git Bash | `HKLM\SOFTWARE\GitForWindows\InstallPath`, `%ProgramFiles%\Git`, `%ProgramFiles(x86)%\Git`, `%LOCALAPPDATA%\Programs\Git`, scoop `apps\git\current` | `"…\bin\bash.exe" --login -i` | `git-bash.exe` |
| Nushell | `%ProgramFiles%\nu\bin`, `%LOCALAPPDATA%\Programs\nu\bin`, `%LOCALAPPDATA%\Microsoft\WinGet\Links`, `%USERPROFILE%\.cargo\bin`, scoop shims, then `PATH` | `"…\nu.exe"` | nu.exe |
| MSYS2 | `C:\msys64` (and `%SystemDrive%`) | `"…\msys2_shell.cmd" -defterm -here -no-start -ucrt64` | `ucrt64.ico`, else `msys2.ico` |
| Cygwin | `C:\cygwin64`, `C:\cygwin` | `"…\bin\bash.exe" --login -i` | `Cygwin-Terminal.ico`, else `Cygwin.ico` |
| WSL distributions | `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\{GUID}\DistributionName` (Windows 10+; none on Windows 7) | `%SystemRoot%\System32\wsl.exe -d NAME` (`--cd ~` from build 19041) | the distribution's `ShortcutPath` icon, else wsl.exe |

PowerShell 7 instances are ordered and named as Windows Terminal does
(`PowerShellCoreProfileGenerator.cpp`): the best instance is "PowerShell", the
others "PowerShell 7 (x86)", "PowerShell 7 Preview", "PowerShell (msix)",
"PowerShell (scoop)", "PowerShell (dotnet global)". WSL skips
`docker-desktop*` and `rancher-desktop*` as WT does, but reads the registry
instead of running `wsl.exe -l` as VS Code does. Git Bash, MSYS2 and Cygwin
follow VS Code's `terminalProfiles.ts`; MSYS2 uses the launcher MSYS2
documents for terminals, so the starting directory is kept without extra
environment variables. Windows Terminal fragments, Visual Studio developer
shells, SSH hosts and Azure Cloud Shell are not sources (the last at the
owner's request).

The order is the table's, then configured profiles in the order they first
appear; the `command` profile comes first. Ctrl+Shift+N counts visible
profiles in that order.

On Linux and macOS (ports to come), detection reads `/etc/shells` as VS Code
does: absolute paths, not `nologin`/`false`, named by file name, the full path
when two share a name. The parser is portable and tested now; nothing calls it
until a port exists.

## Icons

An icon is read with `SHDefExtractIconW` at the exact size needed (16 px times
the DPI scale for menus, tabs and lists), when it is first drawn, and kept for
the life of the process; nothing is read at startup. A missing or unreadable
icon shows Voyager7's own. Configured icons take the same forms.

## Interface

- **New-tab dropdown**: a ▾ button right of + opens a menu with the visible
  profiles (icon, name, Ctrl+Shift+N, the default in bold), then Settings,
  Command Palette and About, as in WT. A click opens a tab; Shift+click a new
  window; Alt+click a split (WT's modifiers).
- **+ button**, `new_tab`, `new_window` and `new_split` use the default
  profile.
- **Palette**: "New Tab…" and "Split…" open a list of the profiles
  (Backspace on an empty search returns).
- **Context menu**: the Tab and Split submenus end with one row per profile.
- **Tabs** show their profile's icon and tab colour.
- **Settings window**: a Profiles page lists every profile with its icon and
  source (Detected, Config, `command`), and edits name, command line, starting
  directory (with "Use parent process directory"), icon, tab title, tab
  colour, run as Administrator, hidden, and which profile is the default. Add
  creates a configured profile; a detected one can be hidden or overridden,
  not deleted. Changes are staged and applied with the rest of the
  configuration.

## Keys

New actions: `v7_new_tab_profile:N`, `v7_new_split_profile:N` and
`v7_new_window_profile:N`, where N counts visible profiles from 1. Defaults:
`performable:ctrl+shift+digit_1` … `digit_9` = `v7_new_tab_profile:1` … `9`,
Windows Terminal's keys. Pinned Ghostty binds no Ctrl+Shift+digit on Linux or
Windows, so nothing of Ghostty's changes; `performable:` lets the key reach
the program when that profile does not exist or profiles are off. The digit
row is matched physically (`digit_N`), so it works on layouts where
Shift+digit types a symbol, as Ghostty's own `goto_tab` defaults are.

## Run as Administrator

An elevated profile, opened from a process that is not elevated, starts
`voyager7.exe --v7-profile=NAME --working-directory=DIR` with the `runas` verb
(`ShellExecuteExW`, available on Windows 7). The elevated process joins an
elevated Voyager7 of the same class if one runs (the IPC endpoint already
names the elevation, docs/w68) and otherwise opens its own window, so the
profile opens in an Administrator window, as WT's does. From an elevated
process it opens in place. Declining the UAC prompt does nothing.

## Seams left for later

Per-profile appearance (colours, font, cursor) comes after themes: a later
`v7-profile-<ghostty-key> = NAME=VALUE` family would apply Ghostty keys to a
profile's Surfaces. `v7_core::profiles::Profile` keeps one field for it
(`appearance`, empty today) and the Surface records its profile name, so
nothing else needs to change. Startup-page settings other than the default
profile, and the default terminal application, are separate work.

## Consequences

- Every existing Ghostty and Voyager7 configuration starts the same shell as
  before: Command Prompt via `%COMSPEC%` unless `command` is set.
- `-e` now applies only to the first Surface (Ghostty's meaning).
- Ctrl+Shift+1…9 open profiles on Windows. Programs that want those keys keep
  them when profiles are off or with `keybind = ctrl+shift+digit_1=unbind`.
