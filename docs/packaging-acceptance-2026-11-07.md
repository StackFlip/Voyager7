# Windows packaging acceptance, 2026-11-07

The native installer, console helper, reproducible package task and shell checks
are implemented on main. No branch or push was made. Runtime ConPTY preference
and emoji/font changes are separate agents' work; the package consumes their
pinned sidecar output. No approved golden was changed.

## Artifacts

All sizes are bytes, including PE headers/padding. Version is 0.0.0.

| Artifact | Bytes | Local path |
| --- | ---: | --- |
| Console helper | 8,704 | `build/voyager7.com` (also in ZIP/install) |
| Setup stub / copied uninstaller | 51,200 | `build/Voyager7-Setup-stub.exe` |
| Installer, including fonts and optional ConPTY | 13,757,050 | `dist/Voyager7-Setup.exe` |
| Installer without font payload, measurement only | 2,317,863 | `build/Voyager7-Setup-nofonts.exe` |
| Portable ZIP | 13,705,209 | `dist/voyager7-0.0.0-win64.zip` |
| Standalone-min, bare exe | 3,617,280 | `dist/voyager7-0.0.0-win64-standalone-min.exe` |
| Microsoft conpty.dll | 119,608 | `build/sidecar/conpty/conpty.dll` |
| Microsoft OpenConsole.exe | 1,089,376 | `build/sidecar/conpty/OpenConsole.exe` |

Standalone-min remains below 5,000,000 bytes, with 1,382,720 bytes of headroom.
It contains neither font files nor ConPTY files. Its size includes concurrent
runtime/font/CLI work and must not be presented as packaging-only growth.
The no-font installer above is a size comparison, not a fourth release product.
Standalone-full is deliberately not produced.

The ZIP includes the two launchers, both ConPTY files and Microsoft MIT notice,
Cascadia Mono, both Noto faces and their OFL notices, plus LICENSE/NOTICE. The
project has no root source license grant; packaged LICENSE states that status
without assigning a new license. NOTICE includes the requested Ghostty MIT
attribution for CLI data/boo and a ConPTY attribution.

## Decoder and reproducibility

`cargo xtask decoder-size` builds isolated CRT-free Windows probes with identical
startup/I/O and opt-level s. Both optional decoders have default features off;
XZ uses lzma-rust2 0.25.0 with only its xz feature. All probes pass Win7 imports.

| Probe | Linked bytes | Increment over baseline |
| --- | ---: | ---: |
| No decoder | 7,168 | 0 |
| miniz_oxide 0.8.9 deflate | 19,968 | 12,800 |
| lzma-rust2 0.25.0 XZ | 46,080 | 38,912 |

The actual shipping setup baseline without inflate is 38,912 bytes versus
51,200 with it: **12,288 bytes** incremental cost, including LTO/padding effects.
This is a build comparison, not exact function attribution. Decoder probes are
size measurements, not an alternative production installer implementation.

| Payload | Raw | Deflate -9 | XZ -9e |
| --- | ---: | ---: | ---: |
| Full | 18,222,272 | 13,705,834 | 12,700,976 |
| Without fonts, with ConPTY | 4,838,093 | 2,266,647 | 1,795,936 |

XZ saves 1,004,858 bytes on the full compressed payload. Deflate is retained for
the smaller stub and reuse of the existing bounded no_std decoder; this alpha
accepts that download tradeoff. Shipping output is capped at 32 MiB decompressed,
64 records, 16 MiB per file and 16 MiB for the complete setup image. Records are
validated before writes. ZIP member order, timestamps/attributes and own PE COFF
timestamps are deterministic; third-party signed binaries remain unmodified.

The task has been repeated after clean release relinks; output hashes match.
Logs: `build/package-rebuild.log`, `build/package-rebuild-result.txt`,
`build/decoder-size-final.log`, `build/decoder-sizes.txt`. Reproduction assumes the
same Rust 1.96, Zig 0.17, Python/zlib and pinned inputs/Cargo.lock. The package
is reproducible in this environment, not claimed identical across toolchains.

Final SHA-256 values:

```text
d1818747397e28b5a35b7db8538eb2a3088003db9dc17ca15ddb87dc51ad6ce9  Voyager7-Setup.exe
02e2c79a04cea46c2af2637c7a07e9cfb63d1a22714ae5658661afa1e896edd2  voyager7-0.0.0-win64.zip
74dd9e1822b43655275a4b538ffb987050220a92d9a2c46100dd549b63672b45  voyager7-0.0.0-win64-standalone-min.exe
```

## VM results

`cargo xtask vm-package` and `cargo xtask vm-shells` use Sal's InteractiveToken
under Task Scheduler, not SYSTEM's HKCU. Both guests uninstall at the end.

| Check | Win7 SP1 x64 | Win10 x64 |
| --- | --- | --- |
| Full silent install, files/fonts, resolved shell shortcut | PASS | PASS |
| HKCU user PATH and uninstall metadata (name/version/publisher/size/icon/commands) | PASS | PASS |
| cmd COM helper version, ordering, status, file redirect, pipe | PASS | PASS |
| PowerShell bare resolution and explicit COM helper | PASS (.com) | PASS (.com) |
| Exe with start /wait; console stdout plus redirected stderr | PASS | PASS |
| COM GUI launch exits promptly; live GUI has no console | PASS | PASS |
| Running GUI blocks overwrite; no forced termination | PASS | PASS |
| Same-version overwrite preserves config and saved choices | PASS | PASS |
| Silent uninstall removes folder/shortcut/PATH/key, keeps config | PASS | PASS |
| Disabled choices persist; trailing-separator destination cleans up | PASS | PASS |
| Interactive uninstall waits for Finish before deleting its image | PASS | PASS |
| Modern ConPTY default install and /noconpty | PASS (not offered/absent) | PASS (present / absent) |
| Stub, helper and actual copied uninstaller Win7 import gate | PASS | PASS |
| Native dialog controls/capture | PASS | PASS |
| Full existing CLI action suite (`vm-cli`) | PASS | PASS |
| Portable Git Bash under conhost | Not requested on Win7 | PASS, resolves .exe |
| Portable Git Bash under mintty | Not requested on Win7 | PASS, resolves .exe |
| Nushell | Not requested on Win7 | PASS, follows PATHEXT |

The shell suites check +version, +help, +list-themes exit 1, head pipelines,
file redirection, console output, and finite boo output with a timeout. Actual
same-name EXE/COM probes show Git Bash selects EXE despite COM-first PATHEXT.
Nushell selects COM normally and EXE in a fresh process with reversed PATHEXT.
A closed head pipe can produce the normal broken-pipe diagnostic/status from
boo; it does not hang. A separate Cygwin installation was not tested.

Portable Git and Nushell are fetched to ignored build/ storage and verified
again inside the guest. Extracted copies and downloaded archives are removed
from the guest after successful checks. No UDHR desktop file is modified.

| Test tool | SHA-256 |
| --- | --- |
| [PortableGit 2.51.2 x64](https://github.com/git-for-windows/git/releases/tag/v2.51.2.windows.1) | `f5764d546ff9a2511b50ec4e20424c5f4669de1695abc3fa4128e7f7d4a7b2cd` |
| [Nushell 0.109.1 x64 MSVC ZIP](https://github.com/nushell/nushell/releases/tag/0.109.1) | `9e349288ce5b17ca514e0b3aeab64f50919a1a713c27c9e28c902c2cc7df50cf` |

Dialog screenshots, captured from the actual visible window:

- `/home/sal/dev/Voyager7/build/vm-package/win7-dialog.png`
- `/home/sal/dev/Voyager7/build/vm-package/win10-dialog.png`

Logs: `build/package-final-vm.log`, `build/package-shells-final-vm.log`,
`build/package-cli-final-vm.log` and `build/vm-package/{win7,win10}.log`.
Workspace lint/tests pass, including approved golden comparisons. Early commits
were also checked in exported candidate trees while concurrent edits were in
progress; final integrated workspace checks pass directly in the shared tree.
An independent post-run cleanup audit also confirms the test directories and
Sal's uninstall registration/PATH entry are gone, with no temporary cleanup
worker left behind.

Implementation commits (all on main, no push): `97d1663`, `5fdefe8`, `e1a11f9`,
`2de7dd9`, `71c9bee`, `1991c77`, `6eac9e9`, `fb5e424`. Concurrent font and ConPTY
commits are outside this list. Each implementation commit passed workspace
lint/tests before committing and carries the required co-author trailer.

## Open limits

- Standalone-full and signing remain pending (ADR 0011). All-users scope is implemented below.
- Setup is synchronous on the dialog thread, with per-file progress rather than
  byte-level progress; an elevated all-users worker reports no progress to the
  dialog. Disk-full/registry failures have no transactional rollback.
- Moving to another directory does not migrate/remove the previous directory.
- DPI handling is system-DPI aware; per-monitor transitions and high-DPI VM
  acceptance were not exercised. Settings removal covers the two known config files.
- The complete dependency license inventory and project's own source license
  decision remain pending; all specifically requested notices are included.
- Ctrl+C/Break behavior is implemented by shared console delivery plus the
  helper's wait handler; dedicated control-event automation is not in this matrix.

## Start Menu folder follow-up

Setup now creates `Programs\Voyager7\Voyager7.lnk` and
`Programs\Voyager7\Uninstall Voyager7.lnk`. The latter targets the installed
`uninstall.exe` with empty arguments; that filename selects uninstall behavior
and retains its normal interactive confirmation. Install/upgrade always deletes
the original top-level `Programs\Voyager7.lnk`. `/noshortcut` and uninstall
remove both managed links and the empty product folder, preserving foreign files.

`scripts/check-start-menu.js` passed on both Win7 and Win10 via **guest-agent
SYSTEM session 0** using cscript. Scratch destination was
`C:\v7\start-menu-check\install`, and only that process tree's APPDATA was set to
`C:\v7\start-menu-check\roaming`. Every setup invocation used `/S /D=<scratch>
/nopath`, with fonts/emoji/ConPTY disabled initially. Checks resolved both .lnk
files through WScript.Shell and asserted exact targets and empty arguments;
created a flat legacy link, upgraded and checked its removal; upgraded with
/noshortcut and checked folder removal; enabled shortcuts again in scratch
retained choices, installed, then silently uninstalled and checked folder/key
removal. The scratch copied uninstaller was confirmed gone after its worker exited.

HKCU belonged to SYSTEM, not Sal. The script exported/restored any pre-existing
SYSTEM Voyager7 uninstall registration in a finally block; `/nopath` avoided
adding a PATH entry. Sal's APPDATA, HKCU, installed binaries and running processes
were untouched. Only scratch setup/uninstaller processes ran, with no scheduled
interactive task, screenshot, input injection, or desktop access. Logs:
`build/start-menu-{win7,win10}.log`, `build/bugs-start-menu.log` and
`build/bugs-final-vm-check.log`. An initial attempt to use PowerShell in Win7's
SYSTEM context failed CLR startup (0x80131703); it ran no setup. The successful
portable cscript probe avoids that dependency on both guests.

The combined follow-up standalone-min is **3,629,568 bytes**. Rebuilt package
sizes/hashes and desktop file-delivery receipts are in
`build/bugs-package-final.log` and `build/bugs-delivery.log`. Desktop delivery is
file copying only: neither installer is launched there. Existing historical
artifact hashes above describe the earlier acceptance build.


## All-users scope and PATH follow-up

This follow-up supersedes the original per-user-only scope and the original
`vm-package` desktop test procedure. The current `cargo xtask vm-package` runs
only through the guest agent as SYSTEM in session 0. It never schedules an
interactive task, captures a desktop, or injects input. `vm-shells` remains a
separate desktop-token suite and was not run for this change.

The asInvoker setup defaults to Just me. All users selects 64-bit Program Files,
HKLM Uninstall, common Start Menu and system PATH. Executing that choice requests
runas elevation only when needed, forwarding the chosen directory, exact options
and settings flag. The parent waits for status; Finish launches with the parent's
original token. The installed machine uninstaller detects scope from its own
location and HKLM registration and uses the same elevation path. `/ALLUSERS` and
`/CURRENTUSER` select scope silently; passing both returns 87.

Cross-scope attempts refuse with error 1638 and an explicit interactive message to
uninstall the other copy first. Before elevation, the caller's HKCU is checked;
after elevation, machine installation checks loaded and signed-out local profile
hives. A profile that cannot be inspected blocks installation. Concurrent setup
mutations refuse with 1618. Config remains per user.

PATH root cause: the existing registry write was successful. Both guests read back
the new directory in REG_EXPAND_SZ; their already-running parent retained exactly
its old process PATH. WM_SETTINGCHANGE cannot rewrite a process environment, and
the previous setup launched Finish's child without refreshing its own PATH.
The new shipping refresh combines machine/user registry PATH, expands variables
and calls SetEnvironmentVariableW. It runs after changes and again before Finish
launch (also covering machine workers). An acceptance-only probe deliberately sets
its process PATH to `C:\stale-path`, calls that shipping function, records the
result, and launches `cmd.exe /d /c voyager7 +version` by bare name. Exit 0 on both
VMs proves the child can resolve the installed helper. Existing shells still need
restarting or a manual environment refresh.

Headless acceptance uses a separately compiled setup stub with the compile-time
`VOYAGER7_SETUP_TEST_ID` set. The only behavioral differences are registration name
`Voyager7-Acceptance` and Start Menu folder `Voyager7-Acceptance`; the shipping
payload is appended unchanged. `cargo xtask package` explicitly removes that build
environment variable, so delivery uses the normal product names. The path probe
requires the acceptance feature and is never packaged.

Scratch writes on each guest:

- `C:\v7\scope-check` (setup, probe, script, logs, environment backups and temporary user install).
- `C:\Program Files\Voyager7-Acceptance` (machine install, removed after acceptance).
- SYSTEM's HKCU and HKLM `Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7-Acceptance` (removed).
- SYSTEM's scratch APPDATA at `C:\v7\scope-check\roaming`; common Start Menu
  `Programs\Voyager7-Acceptance` (both managed link folders removed).
- SYSTEM's user PATH and system PATH, exported before testing and restored in a
  finally block; an originally absent user PATH value is deleted after restoration.

Sal's existing binaries, HKCU registration, per-user Start Menu and user PATH were
not changed. Machine-scope detection reads profile registrations without writing
them. Desktop delivery below copies a file only. The first test run left a scratch
foreign file open in JScript, making its cleanup fail; closing the stream fixed
the test. That known scratch folder was removed before rerunning. A second test
assertion used presence of System32 conpty.dll instead of OS build; it was corrected.
Neither failure involved the owner's install. A final Win7 regression then exposed
an existing memory bug: the local RtlGetVersion buffer was OSVERSIONINFOW (276
bytes) but advertised the 284-byte EX size. A session-0 debugger recorded
STATUS_HEAP_CORRUPTION (0xc0000374); stage probes narrowed it to option loading's
version query. The size now comes from size_of of the actual structure, avoiding
the eight-byte overwrite. Temporary diagnostic source/logging was removed before
the final gates. No interactive desktop debugging was used.

Both guests pass full user/machine silent install, same-version upgrades, retained
choices, exact shortcut targets/empty arguments, user/system PATH presence and
type, refreshed child environment, cross-scope refusal in both directions,
option disabling/re-enabling, OS-dependent ConPTY installation, uninstall cleanup
and preservation of a foreign file. A native parent probe also runs the machine
uninstaller with the original-parent PID handoff, confirms cleanup leaves the
image until that parent exits, then verifies deletion after exit. Copied uninstallers, setup and probe pass
Win7 import checks. Logs: `build/scope-vm.log`,
`build/vm-package/{win7,win10}-headless.log`. Workspace lint and tests (including
approved goldens) pass; no golden was changed. Logs: `build/scope-lint.log`,
`build/scope-tests.log`, `build/scope-probe-lint.log`, `build/scope-package.log`.

Owner hand tests still required on both desktops: scope radio keyboard/tab
navigation and directory switching; UAC consent, cancellation/retry and relaunch
for install and uninstall (including cleanup after the original Finish window closes); preservation of options across that relaunch; Finish
launch remaining unelevated; and reopening a shell after PATH changes. On Win7,
verify no ConPTY checkbox/note or unused row; on Win10 verify the checkbox is
present. SYSTEM acceptance exercises the already-elevated machine path and the
exact-choice handoff, not a UAC prompt or the interactive Finish action.

Final artifact sizes: setup stub **59,392**, installer **13,771,420**,
standalone-min **3,629,568** (1,370,432 below the gate), portable ZIP **13,712,162**
bytes. The stub remains CRT-free and is 8,192 bytes above the prior 51,200 baseline.
The final package and file-only desktop delivery receipts are recorded in
`build/scope-package-final.log` and `build/scope-delivery.log`.

The final shipping setup SHA-256 is
`237630a5464ec44317a55bf789ac03e5ad5c1ddabe76bce65997a9eec11ea5d0`.
The identical file is copied to `C:\Users\Sal\Desktop\Voyager7-Setup.exe`
on both guests, with certutil SHA-256 readback. It is not launched there.

## OS-dependent Start Menu and desktop isolation follow-up

This supersedes the uniform product-folder layout above. Setup uses the real
`RtlGetVersion` major/minor: Windows 7 keeps `Programs\Voyager7\Voyager7.lnk`
and `Programs\Voyager7\Uninstall Voyager7.lnk`; Windows 8 and later (>= 6.2)
create only `Programs\Voyager7.lnk`. Modern Start menus hide Uninstall-named
shortcuts; their Uninstall action uses the registered UninstallString through
Programs and Features / Settings. The policy applies to per-user and common
Programs directories. Upgrades remove both managed prior layouts before creating
the current one. `/noshortcut` and uninstall remove either layout, preserving
foreign files in a product folder.

The session-0 scratch suite seeds both layouts and checks migration, exact
resolved targets and empty arguments for both installation scopes. It also
checks user and machine `/noshortcut`, reenabling shortcuts, and uninstall with
both legacy layouts present. Acceptance uses `Voyager7-Acceptance` for the
product folder **and top-level link**, with isolated registration and scratch
APPDATA. Sal's current all-users Win10 install and its existing Start Menu
folder are untouched. Results are in `build/boo-screen-vm-package.log` and
`build/vm-package/{win7,win10}-headless.log`.

Default `cargo xtask vm-package` never registers the Sal InteractiveToken task
and never reads desktop pixels. It verifies the SYSTEM token and renders the
welcome, progress and completion dialogs before ShowWindow using acceptance-only
WM_PRINT, pulling six BMPs to `build/vm-package/`. `vm-package --desktop` is the
explicit opt-in to the older desktop dialog/CopyFromScreen suite; `vm-shells`
remains a separate explicitly requested desktop suite. Neither was run here.
Default acceptance checks installation behavior and native dialog rendering;
interactive focus, compositor appearance, UAC and Finish remain desktop checks.

Final checks pass on both guests, including the seeded mixed-layout migrations
and restoration audits. All six WM_PRINT images were inspected. Workspace lint,
workspace tests (approved goldens unchanged), size gate, Win7 import check,
vm-smoke (46 fixtures per guest) and vm-cli pass. Logs use
`build/boo-screen-{lint,tests,size,imports,smoke,cli,vm-package}.log`.

The final standalone-min is **3,652,608 bytes** (1,347,392 under the limit), setup
stub **68,096**, setup **13,793,047**, and portable ZIP **13,724,657** bytes.
Final setup SHA-256:
`50d064bd5f3d3119ca18b8173cb05a2fb14556497a27b986e93341b3ead16f97`.
The installer is delivered as a file only to
`C:\Users\Sal\Desktop\Voyager7-Setup.exe` on each VM, with certutil SHA-256
readback recorded in `build/boo-screen-delivery.log`. It is not launched.


## Uninstaller directory and registry types follow-up

The installed uninstaller targets its own image's parent directory. `/D=` is
ignored for uninstall, including elevated relaunch; setup and the separately
named temporary cleanup worker retain their directory argument. Scope inference
matches normalized HKLM InstallLocation. Explicit machine scope is forwarded on
elevation, and integration ownership is checked again under the setup lock.

| Selected scope's InstallLocation vs own folder | Managed files | Registration, Start Menu, PATH | Explicit settings removal |
| --- | --- | --- | --- |
| Match (case-insensitive, trailing backslashes ignored) | Own folder | Remove in selected scope | Allowed |
| Missing or different | Own folder | Preserve | Preserve |

Host unit tests cover absent/different/matching locations, case and trailing
separators, ignored uninstall `/D=`, and the cleanup worker's retained `/D=`.
The default session-0 `cargo xtask vm-package` passed on Win7 and Win10:

- (a) Custom `C:\v7\scope-check\user` install uninstalled its own files/image,
  registration, shortcuts and PATH despite an unrelated `/D=`; uppercase and a
  trailing backslash in InstallLocation still matched. Machine uninstall and the
  original-parent `/waitpid` cleanup check also passed.
- (b) Each scope's complete install was copied to `C:\v7\scope-check\copied`.
  Its uninstaller was invoked with explicit scope and `/D=` pointing at the
  registered install. Only the copied folder disappeared. Registered file
  inventories (names/sizes), complete `reg query` metadata, PATH and exact shortcut
  targets/arguments remained intact. The registered install then passed upgrade
  and normal uninstall checks.
- `reg query` showed all eight uninstall string values as REG_SZ in both scopes.
  Legacy REG_EXPAND_SZ InstallLocation/Choices were loaded during upgrades and
  rewritten as REG_SZ. User/system PATH remained REG_EXPAND_SZ.
- Both finally-block restoration audits passed: original user/system PATH restored,
  no acceptance registration or shortcuts left. Acceptance uses its isolated
  product name and SYSTEM HKCU, with no Sal desktop task or desktop access.

Evidence: `build/uninstall-vm.log` and
`build/vm-package/{win7,win10}-headless.log`. Workspace lint and tests, the
5,000,000-byte size gate, setup/helper Win7 imports and actual copied-uninstaller
imports all pass. Logs: `build/uninstall-{lint,tests,size,imports}.log`.
No approved goldens changed. Interactive UAC consent remains an owner check;
the existing elevation handoff was preserved and the SYSTEM machine path tested.

Final `nix develop -c cargo xtask package` output
(`build/uninstall-package-final.log`): stub/uninstaller **69,120**, setup
**13,794,071**, standalone-min **3,652,608** (headroom **1,347,392**), ZIP
**13,724,657** bytes. Setup SHA-256:
`d047290acc93375be2fb7d173d230bfb563d81a49dac21ee2e5007eb38e0631d`.
The shipping installer was copied only, never launched, to
`C:\Users\Sal\Desktop\Voyager7-Setup.exe` on both VMs, with certutil SHA-256
readback in `build/uninstall-delivery.log`. Changes committed directly on main;
no branch or push.
