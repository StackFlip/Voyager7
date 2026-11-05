#!/usr/bin/env python3
"""Fail if a PE file imports anything Windows 7 SP1 (fully updated, with UCRT) lacks.

Usage: scripts/check-win7-imports.py FILE.dll|FILE.exe [...]

Allowlist approach for system DLLs would be ideal; for now we use a denylist of
imports known to be missing on Win7, plus a rule that any api-ms-win-* set other
than the UCRT (api-ms-win-crt-*) is rejected, since Win7 lacks most of them.
"""
import subprocess, sys, re

# Known absent on Windows 7 SP1 (introduced in Windows 8 or later).
DENY = {
    "ntdll.dll": {"RtlWaitOnAddress", "RtlWakeAddressAll", "RtlWakeAddressSingle",
                  "NtWaitForAlertByThreadId", "NtAlertThreadByThreadId",
                  "NtAlertMultipleThreadByThreadId", "RtlGetSystemTimePrecise",
                  "NtSetInformationVirtualMemory"},
    "kernel32.dll": {
        "WaitOnAddress", "WakeByAddressAll", "WakeByAddressSingle",
        "DiscardVirtualMemory", "OfferVirtualMemory", "ReclaimVirtualMemory",
        "PrefetchVirtualMemory", "GetSystemTimePreciseAsFileTime",
        "CreateFile2", "SetThreadDescription", "GetThreadDescription",
        "CreatePseudoConsole", "ResizePseudoConsole", "ClosePseudoConsole",
        "GetCurrentThreadStackLimits", "VirtualAlloc2", "MapViewOfFile3",
        "GetProcessMitigationPolicy", "SetProcessMitigationPolicy",
    },
    "bcryptprimitives.dll": {"ProcessPrng"},
}

def imports(path):
    out = subprocess.run(["objdump", "-p", path], capture_output=True, text=True, check=True).stdout
    dll, res = None, {}
    for line in out.splitlines():
        m = re.match(r"\s*DLL Name: (\S+)", line)
        if m:
            dll = m.group(1).lower(); res.setdefault(dll, set()); continue
        # "vma  hint  name" (older objdump) or "vma  <none>|ordinal  hint  name" (binutils 2.4x)
        m = re.match(r"\s+[0-9a-f]{6,}\s+(?:<none>\s+|\d+\s+)?[0-9a-f]+\s+(\S+)\s*$", line) \
            or re.match(r"\s+[0-9a-f]{6,}\s+\d+\s+(\S+)\s*$", line)
        if dll and m:
            res[dll].add(m.group(1))
    return res

bad = 0
for path in sys.argv[1:]:
    imps = imports(path)
    if sum(len(v) for v in imps.values()) == 0:
        print(f"{path}: parsed zero imports; checker is broken for this objdump"); sys.exit(2)
    for dll, syms in sorted(imps.items()):
        if dll.startswith("api-ms-win-") and not dll.startswith("api-ms-win-crt-"):
            print(f"{path}: {dll}: API set not available on Win7"); bad += 1
        for s in sorted(syms & DENY.get(dll, set())):
            print(f"{path}: {dll}!{s}: not available on Win7"); bad += 1
print("OK: no known post-Win7 imports" if not bad else f"FAIL: {bad} post-Win7 import(s)")
sys.exit(1 if bad else 0)
