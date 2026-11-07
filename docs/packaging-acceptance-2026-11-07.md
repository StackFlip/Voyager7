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

- Standalone-full, all-users installation and signing remain pending (ADR 0011).
- Setup is synchronous on the dialog thread, with start/finish progress rather
  than byte-level progress. Disk-full/registry failures have no transactional rollback.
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
