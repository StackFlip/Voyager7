#!/usr/bin/env python3
"""Use Zig's import libraries without its CRT or Rust's MinGW startup objects."""
import os
import sys
import subprocess
import shlex
from pathlib import Path

# Rust emits these target defaults even for no_std; our platform owns startup.
DROP = {"-lgcc", "-lgcc_eh", "-lmsvcrt", "-lmingw32", "-lmingwex",
        "-l:libpthread.a", "-lpthread", "-fno-use-linker-plugin"}
args = [arg[4:] if arg.startswith("-Wl,") and arg.endswith(".def") else arg
        for arg in sys.argv[1:] if arg not in DROP]
console = any("voyager7_console" in arg or "voyager7-console" in arg for arg in args if arg.endswith(".exe"))
command = ["zig", "cc", "-target", "x86_64-windows-gnu", "-nostdlib",
                  "-Wl,--entry,mainCRTStartup", "-Wl,--subsystem," + ("console" if console else "windows"),
                  "-Wl,--major-subsystem-version,6", "-Wl,--minor-subsystem-version,1", *args]
result = subprocess.run(command, env={**os.environ, "ZIG_VERBOSE_LINK": "1"}, capture_output=True)
if result.returncode == 0 and "-o" in args:
    output = args[args.index("-o") + 1]
    for line in result.stderr.decode().splitlines():
        if line.startswith("lld-link "):
            # Zig's cc flag parser does not forward map switches. Replay its exact
            # link with the bundled LLD while Rust's temporary inputs still exist.
            mapped = subprocess.run(["zig", "lld-link", *shlex.split(line)[1:],
                                     "-timestamp:0", "-lldmap:" + output + ".map"], capture_output=True)
            if mapped.returncode:
                sys.stderr.buffer.write(mapped.stderr)
                sys.exit(mapped.returncode)
sys.stdout.buffer.write(result.stdout)
if result.returncode:
    sys.stderr.buffer.write(result.stderr)
sys.exit(result.returncode)
