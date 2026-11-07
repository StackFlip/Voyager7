#!/usr/bin/env python3
"""Compatibility entry point; shipping fetch/verification lives in cargo xtask sidecar."""
from pathlib import Path
import shutil
import subprocess

root = Path(__file__).resolve().parents[1]
subprocess.run(["cargo", "xtask", "sidecar"], cwd=root, check=True)
output = root / "build" / "conpty-experiment"
output.mkdir(parents=True, exist_ok=True)
for name in ["conpty.dll", "OpenConsole.exe", "LICENSE.txt"]:
    shutil.copyfile(root / "build" / "sidecar" / "conpty" / name, output / name)
