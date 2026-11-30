#!/usr/bin/env python3
"""Benchmark Ghostty and Alacritty on a fresh, private Xvfb display."""
import argparse
import ctypes as c
import json
import os
from pathlib import Path
import select
import shlex
import subprocess
import sys
import tempfile
import time

from workload import generate, generate_suite

COLORS = [(241, 21, 181), (26, 222, 154), (213, 64, 25), (89, 182, 219)]


def wait_until(condition, deadline, description):
    while time.monotonic() < deadline:
        if result := condition():
            return result
        time.sleep(0.015)
    raise TimeoutError(description)


def fixture(root):
    import termios
    import tty

    tty.setraw(sys.stdin)
    for index, workload in enumerate((None, "history", "burst", None)):
        if index == 3:
            if os.read(0, 1) != b"x":
                raise RuntimeError("unexpected input")
        elif workload:
            wait_until(
                (root / f"go-{workload}").exists,
                time.monotonic() + 45,
                f"no {workload} trigger",
            )
            subprocess.run(["cat", str(root / (workload + ".bin"))], check=True)
        r, g, b = COLORS[index]
        output = f"\x1b[2J\x1b[H\x1b[48;2;{r};{g};{b}m        \x1b[0m  perf> "
        os.write(1, output.encode())
    termios.tcdrain(1)
    os.read(0, 1)


def tab_fixture(root):
    (root / f"tab-{os.getpid()}").touch()
    wait_until((root / "close-tabs").exists, time.monotonic() + 45, "no tab close signal")


class Display:
    def __init__(self, env):
        self.env = env
        self.lib = c.CDLL("libX11.so.6")
        for name, result, args in (
            ("XOpenDisplay", c.c_void_p, [c.c_char_p]),
            ("XGetImage", c.c_void_p, [c.c_void_p, c.c_ulong, c.c_int, c.c_int,
                                       c.c_uint, c.c_uint, c.c_ulong, c.c_int]),
            ("XGetPixel", c.c_ulong, [c.c_void_p, c.c_int, c.c_int]),
            ("XDestroyImage", c.c_int, [c.c_void_p]),
            ("XCloseDisplay", c.c_int, [c.c_void_p]),
        ):
            function = getattr(self.lib, name)
            function.restype = result
            function.argtypes = args
        self.handle = self.lib.XOpenDisplay(env["DISPLAY"].encode())
        if not self.handle:
            raise RuntimeError("XOpenDisplay failed")

    def window(self, pid):
        result = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--pid", str(pid)],
            env=self.env, capture_output=True, text=True, check=False,
        )
        return next((int(number) for number in result.stdout.split()), None)

    def marker(self, window, index):
        # Read only the first 160x154 pixels of our window. The markers never
        # appear in output data so a visible match means the prompt has rendered.
        image = self.lib.XGetImage(self.handle, window, 0, 0, 160, 154, -1, 2)
        if not image:
            return False
        expected = COLORS[index]
        try:
            for y in range(4, 154, 7):
                pixel = self.lib.XGetPixel(image, 14, y)
                rgb = ((pixel >> 16) & 255, (pixel >> 8) & 255, pixel & 255)
                if all(abs(a - b) <= 12 for a, b in zip(rgb, expected)):
                    return True
            return False
        finally:
            self.lib.XDestroyImage(image)

    def send(self, command):
        subprocess.run(["xdotool", *command], env=self.env, check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def close(self):
        self.lib.XCloseDisplay(self.handle)


def memory(pid):
    fields = {}
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]:
        key, value = line.split(":", maxsplit=1)
        fields[key] = int(value.split()[0])
    return dict(rss_kib=fields["Rss"], pss_kib=fields["Pss"],
                private_kib=fields["Private_Clean"] + fields["Private_Dirty"])


def cpu(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def run_trial(app, display, root, tabs_only=False):
    for name in ("history", "burst"):
        (root / f"go-{name}").unlink(missing_ok=True)
    command = [sys.executable, __file__, "--fixture", str(root)]
    (root / "close-tabs").unlink(missing_ok=True)
    for signal in root.glob("tab-*"):
        signal.unlink()
    if app == "ghostty":
        args = ["/usr/bin/ghostty", "--config-default-files=false",
                "--gtk-single-instance=false", "--window-width=100",
                "--window-height=30", "--cursor-style-blink=false",
                "--scrollback-limit=67108864",
                "--confirm-close-surface=false",
                "--command=" + shlex.join([sys.executable, __file__, "--tab-fixture", str(root)]),
                "-e", *command]
    else:
        args = ["/usr/bin/alacritty", "--config-file", str(root / "alacritty.toml"),
                "-e", *command]
    started = time.monotonic()
    log = root / f"{app}.log"
    with log.open("a") as stream:
        process = subprocess.Popen(args, env=display.env, cwd=root, stdout=stream, stderr=stream)
        try:
            def get_window():
                if process.poll() is not None:
                    raise RuntimeError(f"{app} exited with {process.returncode}")
                return display.window(process.pid)

            window = wait_until(get_window, started + 15, "no PID-matched window")

            def rendered(index, timeout=15):
                return wait_until(lambda: display.marker(window, index),
                                  time.monotonic() + timeout, f"no rendered marker {index}")

            rendered(0)
            result = {"app": app, "startup_ms": (time.monotonic() - started) * 1000}
            time.sleep(0.75)
            result["idle"] = memory(process.pid)
            if tabs_only:
                display.send(["windowfocus", str(window)])
                for count in range(1, 10):
                    display.send(["key", "ctrl+shift+t"])
                    wait_until(lambda: len(list(root.glob("tab-*"))) == count,
                               time.monotonic() + 4, "tab process did not start")
                time.sleep(0.75)
                result["tabs10"] = memory(process.pid)
                (root / "close-tabs").touch()
                rendered(0, 8)
                time.sleep(1.5)
                result["tabs_closed"] = memory(process.pid)
                time.sleep(8.5)
                result["tabs_closed_10s"] = memory(process.pid)
                return result
            begin = cpu(process.pid)
            time.sleep(5)
            result["idle_cpu_ms_over_5s"] = (cpu(process.pid) - begin) * 1000
            for index, name in enumerate(("history", "burst"), 1):
                begin = cpu(process.pid)
                started = time.monotonic()
                (root / f"go-{name}").touch()
                rendered(index, 75)
                result[f"{name}_seconds"] = time.monotonic() - started
                result[f"{name}_cpu_ms"] = (cpu(process.pid) - begin) * 1000
                time.sleep(0.75)
                result[name] = memory(process.pid)
            # Xvfb is private to this harness and the sole visible window was
            # identified through its PID immediately above.
            display.send(["windowfocus", str(window)])
            started = time.monotonic()
            display.send(["key", "x"])
            rendered(3)
            result["input_to_marker_ms"] = (time.monotonic() - started) * 1000
            return result
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def main(destination, repeats, tabs_only, suite):
    destination = destination.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="v7-headless-", dir=destination) as directory:
        root = Path(directory)
        (generate_suite if suite else generate)(root)
        (root / "alacritty.toml").write_text(
            "[window.dimensions]\ncolumns = 100\nlines = 30\n"
            "[scrolling]\nhistory = 100000\n[cursor]\nstyle = { blinking = 'Never' }\n"
        )
        env = {key: value for key, value in os.environ.items() if key not in (
            "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS",
        )}
        env.update(GDK_BACKEND="x11", LIBGL_ALWAYS_SOFTWARE="1",
                   XDG_CONFIG_HOME=str(root / "config"), XDG_CACHE_HOME=str(root / "cache"),
                   XDG_DATA_HOME=str(root / "data"), XDG_STATE_HOME=str(root / "state"),
                   NO_AT_BRIDGE="1", GTK_A11Y="none")
        read_fd, write_fd = os.pipe()
        xvfb = subprocess.Popen(
            ["/usr/bin/Xvfb", "-displayfd", str(write_fd), "-nolisten", "tcp",
             "-screen", "0", "1280x900x24", "-noreset"],
            pass_fds=(write_fd,), env=env, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        os.close(write_fd)
        try:
            if not select.select([read_fd], [], [], 10)[0]:
                raise RuntimeError("Xvfb startup timed out")
            env["DISPLAY"] = ":" + os.read(read_fd, 32).decode().strip()
            display = Display(env)
            try:
                glx = subprocess.check_output(["glxinfo", "-B"], env=env, text=True)
                (destination / "host-glx.txt").write_text(glx)
                data_filename = "host-tabs.jsonl" if tabs_only else "host.jsonl"
                if suite:
                    data_filename = "host-suite.jsonl"
                with (destination / data_filename).open("w", buffering=1) as out:
                    for repetition in range(repeats):
                        for app in (("ghostty",) if tabs_only else ("ghostty", "alacritty")):
                            try:
                                result = run_trial(app, display, root, tabs_only)
                                print(json.dumps(dict(result, repetition=repetition + 1)), file=out)
                            finally:
                                file = root / f"{app}.log"
                                if file.exists():
                                    log_name = "tabs-" + file.name if tabs_only else file.name
                                    (destination / log_name).write_bytes(file.read_bytes())
            finally:
                display.close()
        finally:
            os.close(read_fd)
            xvfb.terminate()
            xvfb.wait(timeout=5)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--fixture":
        fixture(Path(sys.argv[2]))
    elif len(sys.argv) == 3 and sys.argv[1] == "--tab-fixture":
        tab_fixture(Path(sys.argv[2]))
    else:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("destination", type=Path)
        parser.add_argument("--repeats", type=int, default=5)
        modes = parser.add_mutually_exclusive_group()
        modes.add_argument("--tabs-only", action="store_true")
        modes.add_argument("--suite", action="store_true")
        args = parser.parse_args()
        main(args.destination, args.repeats, args.tabs_only, args.suite)
