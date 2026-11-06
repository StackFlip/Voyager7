#!/usr/bin/env python3
"""Use Zig's import libraries without its CRT or Rust's MinGW startup objects."""
import os
import sys

# Rust emits these target defaults even for no_std; our platform owns startup.
DROP = {"-lgcc", "-lgcc_eh", "-lmsvcrt", "-lmingw32", "-lmingwex",
        "-l:libpthread.a", "-lpthread", "-fno-use-linker-plugin"}
args = [arg for arg in sys.argv[1:] if arg not in DROP]
os.execvp("zig", ["zig", "cc", "-target", "x86_64-windows-gnu", "-nostdlib",
                  "-Wl,--entry,mainCRTStartup", "-Wl,--subsystem,windows",
                  "-Wl,--major-subsystem-version,6", "-Wl,--minor-subsystem-version,1", *args])
