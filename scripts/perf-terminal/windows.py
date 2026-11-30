#!/usr/bin/env python3
"""Stage and run the Windows terminal benchmark through the locked guest agent."""
import argparse
import csv
from datetime import datetime
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
import xml.etree.ElementTree as ET
import zipfile
import zlib

from workload import FORMATS, SUITE_BLOCKS

REPO = Path("/home/sal/dev/Voyager7")
HERE = Path(__file__).resolve().parent
BOARD = REPO / "build/fixes/test-perf/BOARD.md"
OUTPUT = REPO / "build/fixes/sol-perf"
BASE = r"C:\v7\sol-perf"
TASK = "Voyager7-sol-perf"
V7_CONFIG = """config-default-files = false
window-save-state = never
window-width = 100
window-height = 30
cursor-style-blink = false
scrollback-limit-bytes = 100000000
scrollback-limit-lines = 100000
shell-integration = none
v7-profile-detect = false
v7-profile-fragments = false
confirm-close-surface = false
"""
ALACRITTY_CONFIG = """[window.dimensions]
columns = 100
lines = 30
[scrolling]
history = 100000
[cursor]
style = { blinking = 'Never' }
"""
ASSETS = {
    "ConEmuPack.230724.7z": "2a9b98ebecaede62665ef427b05b3a5ccdac7bd3202414fc0f4c10825b4f4ea2",
    "Microsoft.WindowsTerminal_1.25.2733.0_x64.zip": "bf3ef2012f6c44d8340a4c58125acc9498d19b580f9890dc043cdf831852e796",
    "Alacritty-v0.17.0-portable.exe": "5ad70ddc5c2a2bfe84084a2c4c73558e9360914f035a902d7a69277be7249f1f",
    "WezTerm-windows-20240203-110809-5046fc22.zip": "57e5d03b585303d81e8b8e96d1230362852eb39aca92b3b29c7a42cfb82f9ac4",
}
TERMINALS = {"win7": ("voyager7", "conhost", "conemu"),
             "win10": ("voyager7", "conhost", "conemu", "wt", "alacritty", "wezterm")}
FAMILY_IMAGES = {
    "voyager7": {"voyager7.exe", "conhost.exe", "openconsole.exe"},
    "conhost": {"conhost.exe"},
    "conemu": {"conemu64.exe", "conemuc64.exe", "conemuc.exe", "conhost.exe"},
    "wt": {"windowsterminal.exe", "openconsole.exe"},
    "alacritty": {"alacritty.exe", "conhost.exe", "openconsole.exe"},
    "wezterm": {"wezterm-gui.exe", "wezterm-mux-server.exe", "conhost.exe", "openconsole.exe"},
}


def sidecar_image(executable, hook, destination):
    """Select the matching packaged sidecar without using Windows' user cache."""
    image = executable.read_bytes()
    trailer_size = 44
    if not image.endswith(b"V7HOOK02") or len(image) <= trailer_size:
        raise ValueError("expected a Voyager7 package with a hook overlay")
    compressed_size = int.from_bytes(image[-12:-8], "little")
    payload_end = len(image) - trailer_size
    start = payload_end - compressed_size
    if not 0 < start < payload_end:
        raise ValueError("invalid hook overlay size")
    installed = hook.read_bytes()
    if (hashlib.sha256(installed).digest() != image[payload_end:-12]
            or zlib.decompress(image[start:payload_end]) != installed):
        raise ValueError("hook overlay and sidecar differ")
    destination.write_bytes(image[:start])
    return destination


def prepare(stage, downloads, package, sevenzip, zig):
    stage.mkdir(parents=True, exist_ok=True)
    for name, console in (("controller", "windows"), ("fixture", "console")):
        subprocess.run(
            [zig, "cc", "-target", "x86_64-windows.win7-gnu", "-municode",
             f"-Wl,--subsystem,{console}", "-O2", "-Wall", "-Wextra", "-Werror",
             str(HERE / "windows.c"), "-o", str(stage / f"{name}.exe"),
             "-lgdi32", "-luser32", "-lpsapi", "-lshell32"], check=True,
        )
    for name, expected in ASSETS.items():
        with (downloads / name).open("rb") as file:
            actual = hashlib.file_digest(file, "sha256").hexdigest()
        if actual != expected:
            raise ValueError(f"bad official asset hash for {name}: {actual}")
    conemu = stage / "conemu"
    conemu.mkdir(exist_ok=True)
    subprocess.run(
        [sevenzip, "x", "-y", "-o" + str(conemu), str(downloads / "ConEmuPack.230724.7z"),
         "ConEmu64.exe", "ConEmu/ConEmuC64.exe", "ConEmu/ConEmuCD64.dll",
         "ConEmu/ConEmuHk64.dll", "ConEmu/ConEmuC.exe", "ConEmu/ConEmuCD.dll",
         "ConEmu/ConEmuHk.dll"], check=True, stdout=subprocess.DEVNULL,
    )
    for name, destination, stripped_root in (
        ("Microsoft.WindowsTerminal_1.25.2733.0_x64.zip", "wt", True),
        ("WezTerm-windows-20240203-110809-5046fc22.zip", "wezterm", True),
        (package, "voyager7", False),
    ):
        path = downloads / name
        with zipfile.ZipFile(path) as archive:
            for item in archive.infolist():
                parts = Path(item.filename).parts
                if stripped_root:
                    parts = parts[1:]
                if item.is_dir() or not parts or Path(parts[-1]).suffix == ".pdb":
                    continue
                target = (stage / destination).joinpath(*parts)
                target.parent.mkdir(exist_ok=True, parents=True)
                target.write_bytes(archive.read(item))
    shutil.copyfile(downloads / "Alacritty-v0.17.0-portable.exe", stage / "alacritty.exe")
    (stage / "wt/.portable").touch()
    wt_settings = stage / "wt/settings"
    wt_settings.mkdir(exist_ok=True)
    profile = "{0b01f7a6-6511-47c2-b662-dc1c1ba42018}"
    (wt_settings / "settings.json").write_text(json.dumps({
        "defaultProfile": profile,
        "initialCols": 100, "initialRows": 30,
        "startOnUserLogin": False, "showTabsInTitlebar": True,
        "disabledProfileSources": ["Windows.Terminal.Wsl", "Windows.Terminal.Azure",
                                   "Windows.Terminal.PowershellCore", "Windows.Terminal.SSH"],
        "profiles": {"defaults": {"historySize": 100000, "closeOnExit": "always", "cursorShape": "filledBox"},
                     "list": [{"guid": profile, "name": "Sol perf",
                               "commandline": BASE + r"\fixture.exe vt tab"}]},
        "actions": [{"id": "Sol.Perf.NewTab", "command": {"action": "newTab", "profile": profile}},
                    {"id": "Sol.Perf.Split", "command": {"action": "splitPane", "profile": profile}}],
        "keybindings": [{"keys": "f8", "id": "Sol.Perf.NewTab"},
                        {"keys": "f9", "id": "Sol.Perf.Split"}],
    }))
    (stage / "wezterm.lua").write_text(
        "local w = require 'wezterm'\n"
        "return { front_end = 'Software', initial_cols = 100, initial_rows = 30, scrollback_lines = 100000, "
        "cursor_blink_rate = 0, automatically_reload_config = false, check_for_updates = false, "
        f"default_prog = {{[[{BASE}\\fixture.exe]], 'vt', 'tab'}}, "
        "keys = {{key = 'F8', mods = 'NONE', action = w.action.SpawnTab 'CurrentPaneDomain'}, "
        "{key = 'F9', mods = 'NONE', action = w.action.SplitHorizontal {domain = 'CurrentPaneDomain'}}} }\n"
    )
    (stage / "alacritty.toml").write_text(ALACRITTY_CONFIG)
    (stage / "ConEmu.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<key name="Software"><key name="ConEmu"><key name=".Vanilla">'
        '<value name="Tabs" type="hex" data="01"/>'
        '<value name="SetDefaultTerminal" type="hex" data="00"/>'
        '<value name="Update.CheckOnStartup" type="hex" data="00"/>'
        '<value name="Update.CheckHourly" type="hex" data="00"/>'
        '</key></key></key>\n'
    )
    for name, data in SUITE_BLOCKS.items():
        (stage / f"sample-{name}.utf16").write_bytes((data * 1024).encode("utf-16-le"))
    for mode in ("plain", "vt"):
        (stage / f"voyager7-{mode}.config").write_text(
            V7_CONFIG + f"command = {BASE}\\fixture.exe {mode} tab\n"
        )
        lines = "".join(FORMATS[i % 4].format(i) + "\r\n" for i in range(10000))
        if mode == "plain":
            lines = re.sub(r"\x1b\[[0-9;]+m", "", lines)
        (stage / f"sample-{mode}.utf16").write_bytes(lines.encode("utf-16-le"))


class Guest:
    def __init__(self, domain):
        self.domain = domain
        self.output = OUTPUT / domain
        self.output.mkdir(parents=True, exist_ok=True)
        self.env = dict(os.environ, WIN7VM_DOMAIN=domain, WIN7VM_URI="qemu:///system")

    def vm(self, *args, check=True):
        result = subprocess.run(
            ["flock", "-w", "60", str(REPO / "build/vm.lock"),
             "python3", str(REPO / "scripts/win7vm.py"), *map(str, args)],
            env=self.env, capture_output=True, text=True, check=False,
        )
        if check and result.returncode:
            raise RuntimeError(f"{self.domain} {args}: {result.stdout.strip()} {result.stderr.strip()}")
        return result

    def execute(self, line, timeout=12, check=True):
        if "%" in line or '"' in line:
            raise ValueError("unsupported guest command-line character")
        return self.vm("exec", line, "--timeout", timeout, check=check)

    def guard(self):
        session = self.execute("query session & exit /b 0").stdout
        if not re.search(r"\bconsole\s+Sal\s+\d+\s+Active\b", session, re.I):
            raise RuntimeError(f"{self.domain}: console is not an active Sal session")
        tasks = self.execute("tasklist /fo csv").stdout
        if any(row and row[0].lower() == "logonui.exe" for row in csv.reader(tasks.splitlines())):
            raise RuntimeError(f"{self.domain}: LogonUI is running")

    def check_quiet(self):
        history = BOARD.read_text().split("## VM schedule", 1)[1].split("## Findings", 1)[0]
        for agent in ("fable", "neon"):
            states = []
            for line in history.splitlines():
                if not re.search(rf"\[\s*{agent}\s*\]", line, flags=re.I):
                    continue
                if "both VMs quiet" in line:
                    states.append("quiet")
                states.extend(re.findall(rf"\b{self.domain}\s*(busy|quiet)\b", line, flags=re.I))
            if not states or states[-1].lower() != "quiet":
                raise RuntimeError(f"{self.domain}: waiting for {agent} to post quiet")

    def board(self, status):
        path = BOARD.parent / ".sol-perf-board.lock"
        with path.open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            current = BOARD.read_text()
            clock = datetime.now().strftime("%H:%M")
            prefix = "from" if status == "busy" else "at"
            line = f"- [Sol] {self.domain} {status} {prefix} {clock}"
            before, after = current.split("\n## Findings", 1)
            BOARD.write_text(f"{before.rstrip()}\n{line}\n\n## Findings{after}")

    def install_task(self, terminal, profile):
        template = """<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Principals><Principal id="Bench"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType>
  <RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
  <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
  <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
  <ExecutionTimeLimit>PT2M45S</ExecutionTimeLimit><Hidden>true</Hidden></Settings>
  <Actions Context="Bench"><Exec><Command></Command><Arguments></Arguments>
  <WorkingDirectory></WorkingDirectory></Exec></Actions>
</Task>"""
        tree = ET.fromstring(template)
        namespace = "{http://schemas.microsoft.com/windows/2004/02/mit/task}"
        mode = "plain" if self.domain == "win7" else "vt"
        standalone = ("history-only", "ascii-only", "burst-only", "nushell")
        tabs = "single" if terminal in ("conhost", "alacritty") or profile in standalone else "tabs"
        for tag, value in (("Command", BASE + r"\controller.exe"),
                           ("Arguments", f"{terminal} {mode} {tabs} {profile}"),
                           ("WorkingDirectory", BASE + r"\work")):
            tree.find(f".//{namespace}{tag}").text = value
        ET.register_namespace("", namespace[1:-1])
        local = self.output / "task.xml"
        ET.ElementTree(tree).write(local, encoding="UTF-16", xml_declaration=True)
        self.vm("push", local, BASE + r"\task.xml")
        self.execute(rf"schtasks /create /tn {TASK} /xml {BASE}\task.xml /f")

    def verify_content(self, local, remote):
        with local.open("rb") as file:
            expected = hashlib.file_digest(file, "sha256").hexdigest()
        text = self.execute(f"certutil -hashfile {remote} SHA256").stdout
        lines = [re.sub(r"\s", "", line).lower() for line in text.splitlines()]
        if expected not in lines:
            raise RuntimeError(f"{self.domain}: hash mismatch for {remote}: {text}")
        with (self.output / "stage-checksums.txt").open("a") as log:
            log.write(f"{expected}  {remote}\n")

    def stage(self, source):
        self.check_quiet()
        self.guard()
        self.board("busy")
        try:
            self.execute(rf"mkdir {BASE} 2>nul & exit /b 0")
            for name in ("work", "home", "roaming", "local", "temp"):
                self.execute(rf"mkdir {BASE}\{name} 2>nul & exit /b 0")
            names = ["controller.exe", "fixture.exe", "ConEmu.xml",
                     "voyager7", "conemu", "sample-ascii.utf16"]
            if self.domain == "win7":
                names += ["voyager7-plain.config", "sample-plain.utf16"]
            else:
                names += ["voyager7-vt.config", "sample-vt.utf16", "wt", "wezterm",
                          "wezterm.lua", "alacritty.exe", "alacritty.toml", "sample-cursor.utf16"]
            # Windows 10 tar is built in. Preserve the official portable folder
            # layouts and marker while keeping the transfer in a single archive.
            if self.domain == "win10":
                archive = self.output / "stage.zip"
                with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=3) as bundle:
                    for name in names:
                        path = source / name
                        files = sorted(path.rglob("*")) if path.is_dir() else (path,)
                        for file in files:
                            member = file.relative_to(source).as_posix()
                            if file.is_file() and member not in (
                                "wezterm/wezterm.exe", "wezterm/wezterm-mux-server.exe",
                            ):
                                bundle.write(file, member)
                self.vm("push", archive, BASE + r"\stage.zip")
                try:
                    self.verify_content(archive, BASE + r"\stage.zip")
                    self.execute(rf"tar -xf {BASE}\stage.zip -C {BASE}", 35)
                finally:
                    self.execute(rf"del /q {BASE}\stage.zip", check=False)
            else:
                for name in names:
                    path = source / name
                    if path.is_dir():
                        self.vm("push-dir", path, BASE + "\\" + name)
                    else:
                        self.vm("push", path, BASE + "\\" + name)
            baseline = source / "voyager7/voyager7.exe"
            if self.domain == "win7":
                baseline = sidecar_image(baseline, baseline.with_name("v7-hook.dll"),
                                         source / "voyager7-with-sidecar.exe")
                self.vm("push", baseline, BASE + r"\voyager7\voyager7.exe")
            for path in ("voyager7/voyager7.exe", "conemu/ConEmu64.exe", "controller.exe", "fixture.exe"):
                local = baseline if path == "voyager7/voyager7.exe" else source / path
                self.verify_content(local, BASE + "\\" + path.replace("/", "\\"))
        finally:
            self.board("quiet")

    def refresh(self, source):
        self.check_quiet()
        self.guard()
        names = ["controller.exe", "fixture.exe", "sample-ascii.utf16"]
        if self.domain == "win10":
            names += ["sample-cursor.utf16", "wezterm.lua", "wt/settings/settings.json"]
        for name in names:
            path = source / name
            destination = BASE + "\\" + name.replace("/", "\\")
            self.vm("push", path, destination)
            self.verify_content(path, destination)

    def clear_work(self):
        self.execute(rf"del /q {BASE}\work\client-*.csv {BASE}\work\*.done {BASE}\work\*.go "
                     rf"{BASE}\work\*.bmp {BASE}\work\*.tmp {BASE}\work\result.csv {BASE}\work\app.log {BASE}\work\fixture-error.txt "
                     rf"{BASE}\work\nu-backend.txt {BASE}\work\nu-backend.txt.hook {BASE}\work\nu-hook-trace.txt "
                     rf"{BASE}\work\*.memory.txt {BASE}\work\stop {BASE}\work\close-tabs "
                     rf"{BASE}\work\history-only {BASE}\work\ascii-only {BASE}\work\burst-only 2>nul & exit /b 0")

    def close_staged_launcher(self, result, output):
        launch = next((line.split(",", 3) for line in result.splitlines()
                       if line.startswith("launch,")), [])
        if len(launch) != 4:
            return False
        _, pid, exe, _ = launch
        if not pid.isdecimal() or not exe.lower().startswith(BASE.lower() + "\\"):
            return False
        listing = self.execute(
            f"wmic process where processid={pid} get CommandLine,ExecutablePath,Name,ProcessId /format:csv"
        ).stdout
        (output / "launcher-cleanup.csv").write_text(listing)
        for line in listing.splitlines():
            parts = line.rsplit(",", 3)
            if len(parts) != 4:
                continue
            command, image, _, current_pid = parts
            if (current_pid.strip() == pid and image.strip('"').lower() == exe.lower()
                    and exe.lower() in command.lower()):
                self.execute(f"taskkill /pid {pid} /f")
                return True
        return False

    def run(self, terminal, repeat, profile):
        self.check_quiet()
        self.guard()
        label = f"{terminal}-{profile}" if profile != "standard" else terminal
        output = self.output / f"{label}-{repeat}"
        if output.exists():
            raise RuntimeError(f"output already exists: {output}")
        output.mkdir()
        lock_path = REPO / f"build/{self.domain}-desktop.lock"
        with lock_path.open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.check_quiet()
            self.guard()
            self.board("busy")
            try:
                self.clear_work()
                self.install_task(terminal, profile)
                self.execute(rf"schtasks /run /tn {TASK}")
                deadline = time.monotonic() + 156
                while time.monotonic() < deadline:
                    time.sleep(1)
                    result = self.vm("pull", BASE + r"\work\result.csv", output / "result.csv", check=False)
                    if result.returncode == 0:
                        break
                    if "guest-file-open" not in result.stderr:
                        raise RuntimeError(result.stderr)
                else:
                    raise TimeoutError("scheduled controller returned no result")
                if terminal in ("alacritty", "wezterm"):
                    self.vm("pull", BASE + r"\work\app.log", output / "app.log", check=False)
                if terminal == "voyager7":
                    self.vm("pull", BASE + r"\work\version.txt", output / "version.txt", check=False)
                if profile == "details":
                    for filename in ("ready.bmp", "burst.bmp", "idle.memory.txt", "tabs10.memory.txt",
                                     "tabs-closed.memory.txt", "history.memory.txt", "burst.memory.txt"):
                        self.vm("pull", BASE + "\\work\\" + filename, output / filename, check=False)
                if profile == "nushell":
                    filenames = [f"nu-{stage}.bmp" for stage in ("start", "list", "scrolled", "help", "resized", "prompt")]
                    if terminal == "voyager7":
                        filenames.extend(("nu-backend.txt", "nu-backend.txt.hook", "nu-hook-trace.txt"))
                    for filename in filenames:
                        self.vm("pull", BASE + "\\work\\" + filename, output / filename, check=False)
                result = (output / "result.csv").read_text(errors="replace")
                print(self.domain, terminal, repeat, result.splitlines()[-2:], flush=True)
                if "launcher_exited=0" in result or "owned_window_closed=0" in result:
                    if not self.close_staged_launcher(result, output) and "owned_window_closed=0" in result:
                        raise RuntimeError("an owned window is still open")
            finally:
                self.execute(rf"type nul > {BASE}\work\stop", check=False)
                self.execute(rf"schtasks /delete /tn {TASK} /f", check=False)
                self.board("quiet")


    def audit(self):
        recorded = set()
        family_images = set().union(*FAMILY_IMAGES.values())
        for path in self.output.glob("*/result.csv"):
            with path.open(errors="replace") as file:
                for row in csv.reader(file):
                    if len(row) >= 7 and row[0] == "proc" and row[3].lower() in family_images:
                        recorded.add((int(row[2]), row[3].lower()))
                    elif len(row) >= 5 and row[0] == "client":
                        recorded.add((int(row[1]), "fixture.exe"))
                    elif len(row) >= 4 and row[0] == "launch":
                        name = row[2].rsplit("\\", 1)[-1].lower()
                        recorded.add((int(row[1]), name))
                    elif len(row) == 2 and row[0] == "controller":
                        recorded.add((int(row[1]), "controller.exe"))
                    elif len(row) == 2 and row[0] == "nu_wrapper":
                        recorded.add((int(row[1]), "fixture.exe"))
                    elif len(row) == 4 and row[0] == "nu":
                        recorded.add((int(row[1]), "nu.exe"))
        tasks = self.execute("tasklist /fo csv").stdout
        live = []
        for row in csv.reader(tasks.splitlines()):
            if len(row) >= 2 and row[1].isdigit() and (int(row[1]), row[0].lower()) in recorded:
                live.append(f"{row[0]} [{row[1]}]")
        listing = self.execute(
            "wmic process get ExecutablePath,Name,ProcessId /format:csv | findstr /i sol-perf & exit /b 0"
        ).stdout
        for row in csv.reader(listing.splitlines()):
            if len(row) == 4 and row[3].isdigit() and row[1].casefold().startswith(BASE.casefold() + "\\"):
                live.append(f"{row[2]} [{row[3]}] under staging folder")
        status = self.execute(rf"schtasks /query /tn {TASK}", check=False)
        if status.returncode == 0:
            live.append(f"registered task {TASK}")
        if live:
            raise RuntimeError(f"{self.domain}: recorded benchmark identities still present: {live}")
        print(f"{self.domain}: all {len(recorded)} recorded process identities and task absent")


    def clean(self):
        self.check_quiet()
        self.guard()
        self.board("busy")
        try:
            self.audit()
            self.execute(rf"if exist {BASE} rd /s /q {BASE}")
            self.execute(rf"if exist {BASE} exit /b 1")
        finally:
            self.board("quiet")
        print(f"{self.domain}: removed the benchmark staging folder")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    prep = sub.add_parser("prepare")
    prep.add_argument("stage", type=Path)
    prep.add_argument("downloads", type=Path)
    prep.add_argument("package", type=Path)
    prep.add_argument("--7z", dest="sevenzip", default="7z")
    prep.add_argument("--zig", default="zig")
    transfer = sub.add_parser("stage")
    transfer.add_argument("domain", choices=TERMINALS)
    transfer.add_argument("source", type=Path)
    refresh = sub.add_parser("refresh")
    refresh.add_argument("domain", choices=TERMINALS)
    refresh.add_argument("source", type=Path)
    for name in ("audit", "clean"):
        operation = sub.add_parser(name)
        operation.add_argument("domain", choices=TERMINALS)
    measure = sub.add_parser("measure")
    measure.add_argument("domain", choices=TERMINALS)
    measure.add_argument("--terminals", nargs="+")
    measure.add_argument("--repeats", type=int, default=3)
    measure.add_argument("--first", type=int, default=1)
    modes = measure.add_mutually_exclusive_group()
    modes.add_argument("--profile", action="store_const", dest="mode", const="details")

    modes.add_argument("--layout", action="store_const", dest="mode", const="layout")
    modes.add_argument("--group", dest="group", choices=("2", "5", "10"))
    modes.add_argument("--tabs-only", action="store_const", dest="mode", const="tabs-only")
    modes.add_argument("--history-only", action="store_const", dest="mode", const="history-only")
    modes.add_argument("--ascii-only", action="store_const", dest="mode", const="ascii-only")
    modes.add_argument("--burst-only", action="store_const", dest="mode", const="burst-only")
    modes.add_argument("--nushell", action="store_const", dest="mode", const="nushell")
    measure.set_defaults(mode="standard")
    args = parser.parse_args()
    if args.action == "prepare":
        prepare(args.stage.resolve(), args.downloads.resolve(), args.package.resolve(),
                args.sevenzip, args.zig)
    elif args.action == "stage":
        Guest(args.domain).stage(args.source)
    elif args.action == "refresh":
        Guest(args.domain).refresh(args.source)
    elif args.action == "audit":
        Guest(args.domain).audit()
    elif args.action == "clean":
        Guest(args.domain).clean()
    else:
        guest = Guest(args.domain)
        terminals = args.terminals or TERMINALS[args.domain]
        if not set(terminals) <= set(TERMINALS[args.domain]):
            parser.error(f"unsupported terminal for {args.domain}: {terminals}")
        if args.mode == "nushell" and (args.domain != "win7" or not set(terminals) <= {"voyager7", "conemu"}):
            parser.error("--nushell requires Win7 and explicitly selects Voyager7, ConEmu, or both")
        for i in range(args.first, args.first + args.repeats):
            for terminal in terminals:
                guest.run(terminal, i, "group" + args.group if args.group else args.mode)


if __name__ == "__main__":
    main()
