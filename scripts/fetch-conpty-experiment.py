#!/usr/bin/env python3
"""Fetch the pinned, unmodified Microsoft test dependency into build/ only."""
import hashlib
from pathlib import Path
import urllib.request
import zipfile

VERSION = "1.25.260930003"
SHA256 = "02b07b349af66d801159bdf9e440d4a1ce78bb951f37fc8609731665afdae7ee"
ROOT = Path(__file__).resolve().parents[1] / "build" / "conpty-experiment"
ROOT.mkdir(parents=True, exist_ok=True)
package = ROOT / "package.nupkg"
url = ("https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/"
       f"{VERSION}/microsoft.windows.console.conpty.{VERSION}.nupkg")
data = urllib.request.urlopen(url, timeout=60).read()
if hashlib.sha256(data).hexdigest() != SHA256:
    raise SystemExit("ConPTY package SHA-256 mismatch; refusing extraction")
package.write_bytes(data)
with zipfile.ZipFile(package) as archive:
    for source, name in [
        ("runtimes/win-x64/native/conpty.dll", "conpty.dll"),
        ("build/native/runtimes/x64/OpenConsole.exe", "OpenConsole.exe"),
    ]:
        content = archive.read(source)
        (ROOT / name).write_bytes(content)
        print(name, len(content), hashlib.sha256(content).hexdigest())
