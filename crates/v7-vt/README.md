# v7-vt

Safe `no_std` ownership of the pinned libghostty-vt C API, with no Rust runtime
dependencies. Raw declarations stay private. A terminal cannot be shared between
threads, mutations require exclusive access, and grid references and title views
never escape their immutable borrow. `dump()` returns owned diagnostic text in
VT-HARNESS 2 format; it is not a Renderer API and allocates diagnostic scratch.

Build Zig explicitly inside the development shell before running Cargo:

```
nix develop -c cargo xtask build-vt
cargo test -p v7-vt
nix develop -c cargo xtask vm-smoke
```

`cargo xtask build-vt` triggers `scripts/build-vt.sh` for both x86_64 Linux and
Windows 7. It accepts a single quoted argument containing space-separated Zig
targets. `build.rs` only links the corresponding prebuilt static archive under
`build/out/<zig-target>/lib`; it does not invoke Zig or mutate the prepared tree.
This keeps Cargo checks independent of Zig source preparation. The existing Linux
SIMD build is used, and the patched scalar CRT-free build is used on Windows.
Other architectures and operating systems are not supported yet.

The allocator descriptor lives in a Box because Ghostty retains its address.
Its static vtable forwards allocate/free/remap to Rust's global allocator, which
is the Win32 process heap in voyager7. Alignment is logarithmic in the C ABI;
callbacks validate conversion to a Rust Layout. In-place resize declines without
changing the allocation. Remap uses realloc and preserves the old block on failure.
Ghostty still uses its own virtual-memory page pool for terminal screen pages;
passing the custom allocator replaces its general allocator, not that page pool.

The integration test reads all 46 corpus inputs and their optional options files,
compares both whole-stream and deterministic chunk feeding with the existing C
harness goldens, and includes invalid dimensions/options and a grapheme exceeding
the stack scratch buffer. Corpus files and goldens are never rewritten.

The Windows platform's entry macro expands the raw entry in the application while
its unsafe attribute is defined in the platform crate. The application retains
`forbid(unsafe_code)`: its safe `run` chooses replay or window startup and owns the
message dispatch loop. Only platform functions touch OS pointers. Panic handling
and ExitProcess remain platform responsibilities.

The platform supplies strong memory symbols; Zig compiler_rt's versions are weak
fallbacks. Keeping the strong provider avoids compiler_rt's bytewise memcmp.
memmove uses REP MOVSB in either direction, restores DF, preserves RSI/RDI, and
returns the destination, including zero-length moves. memcmp compares eight-byte
words, then finds the first differing unsigned byte. The exact assembly is tested
on Linux through the win64 ABI and by --smoke on both Windows guests.

The baseline release exe was 5,632 bytes. The integrated release exe is 2,051,584
bytes (2,045,952 bytes added by VT integration, replay glue, and smoke checks).
This delta is an upper bound on the library's size contribution, not an isolated
measurement of its code. The total remains below the 5 MB budget.

Imports are kernel32.dll, user32.dll and ntdll.dll, with no CRT. Ghostty's TinyIo
vtable retains native file services and random-device I/O; its page pool retains
virtual-memory imports. Release builds already use tinyPanicImpl rather than full
stack tracing. A Windows OutputDebugString panic implementation could replace
stderr writes, but would not remove TinyIo's file imports. Gating TinyIo file
services for embedders would be a separate upstream patch; no patch is needed for
the present size or Windows 7 import gates. Disabling them blindly would also
change Kitty and random-service behavior.

Verified import names (baseline is the subset excluding newly added file/VM
services and all of ntdll):

- kernel32: CloseHandle, CreateFileW, ExitProcess, GetCommandLineW, GetFileSizeEx,
  GetFinalPathNameByHandleW, GetLastError, GetModuleHandleW, GetProcessHeap, HeapAlloc,
  HeapFree, HeapReAlloc, OutputDebugStringA, ReadFile, VirtualAlloc, WriteFile.
- user32 (unchanged): BeginPaint, CreateWindowExW, DefWindowProcW, DestroyWindow,
  DispatchMessageW, EndPaint, GetMessageW, LoadCursorW, PostQuitMessage,
  RegisterClassW, SetTimer, ShowWindow, TranslateMessage, UpdateWindow.
- ntdll: NtAllocateVirtualMemory, NtClose, NtCreateFile, NtDeviceIoControlFile,
  NtFreeVirtualMemory, NtOpenFile, NtQueryInformationFile, NtReadFile,
  NtSetInformationFile, NtWriteFile, RtlAcquireSRWLockExclusive,
  RtlEqualUnicodeString, RtlGetFullPathName_U, RtlReleaseSRWLockExclusive,
  RtlSleepConditionVariableSRW, RtlWakeConditionVariable.

Verification: Linux v7-vt tests pass (46 corpus fixtures, each fed twice, plus two
negative/long-grapheme tests); platform tests pass (argument parsing and 16,384
overlap cases plus comparisons). Windows 7 and Windows 10 both pass --smoke and all
46 replay fixtures. A deliberate 39-column mismatch on Windows 7 exits 1 and its
5,992-byte .actual.txt was pulled and checked. OutputDebugString emission is
implemented but was not captured by a debugger. Import checking passes with the
Nix objdump; the host objdump cannot parse these files with the existing checker.
