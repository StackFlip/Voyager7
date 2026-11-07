#!/usr/bin/env python3
"""Isolated emoji census using the vm-memory probe; guest calls hold build/vm.lock.
Run after cargo xtask sidecar and a Windows release build; requires zig in PATH.
"""
import os
import pathlib
import re
import shutil
import hashlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
os.chdir(ROOT)
OUT = ROOT / 'build/emoji-memory'
OUT.mkdir(exist_ok=True)


def prepare():
    shutil.copyfile(os.environ.get('VOYAGER7_MEASURE_EXE', 'target/x86_64-pc-windows-gnu/release/voyager7.exe'), OUT / 'voyager7.exe')
    payload = (OUT / 'voyager7.exe').read_bytes()
    print('measured executable:', len(payload), hashlib.sha256(payload).hexdigest(), flush=True)
    source = pathlib.Path('xtask/src/memory_probe.c').read_text()
    desktop = pathlib.Path('xtask/src/desktop_probe.c').read_text()
    source = source.replace('#include "desktop_probe.c"', desktop).replace('w18', 'emoji')
    # Only the requested 80x24 idle/emoji census; the standard task retains its tall-grid gate.
    start = source.index('    DEVMODEW original', source.index('#undef mainCRTStartup'))
    end = source.index('    STARTUPINFOW', start)
    source = source[:start] + '    int changed_mode = 0; DEVMODEW original = {0};\n' + source[end:]
    start = source.index('        // Guest DPI')
    end = source.index('    } else check', start)
    source = source[:start] + source[end:]
    (OUT / 'probe.c').write_text(source)
    zig_env = subprocess.check_output(['zig', 'env'], text=True)
    library = re.search(r'\.lib_dir = "([^"]+)"', zig_env).group(1)
    subprocess.run(['zig', 'cc', '-isystem', library + '/libc/include/any-windows-any',
                    '-target', 'x86_64-windows.win7-gnu', '-Os', '-nostdlib',
                    '-Wl,--entry,mainCRTStartup', '-Wl,--subsystem,windows',
                    str(OUT / 'probe.c'), '-lkernel32', '-luser32', '-lgdi32',
                    '-o', str(OUT / 'probe.exe')], check=True)
    harness = pathlib.Path('xtask/src/desktop.rs').read_text()
    xml = re.search(r'r#"(<\?xml.*?</Task>)"#', harness, re.S).group(1)
    (OUT / 'task.xml').write_text(xml.replace('w18', 'emoji'), encoding='utf-16')
    (OUT / 'run.cmd').write_bytes(b'@echo off\r\ndel C:\\v7\\emoji\\done 2>nul\r\nschtasks /create /tn Voyager7Emoji /xml C:\\v7\\emoji\\task.xml /it /f\r\nschtasks /run /tn Voyager7Emoji\r\nfor /l %%i in (1,1,45) do (\r\nif exist C:\\v7\\emoji\\done exit /b 0\r\nping -n 2 127.0.0.1 >nul\r\n)\r\nexit /b 1\r\n')
    (OUT / 'emoji.vt').write_text('\x1b[2J\x1b[H' + '😀👍🏽🇯🇵👨‍👩‍👧‍👦1️⃣♥️ ' * 100)


def guests():
    sys.path.insert(0, str(ROOT / 'scripts'))
    import win7vm as vm
    for domain in ['win7', 'win10']:
        vm.DOM = domain
        vm.run(r'if not exist C:\v7\emoji mkdir C:\v7\emoji')
        vm.push(str(OUT / 'voyager7.exe'), r'C:\v7\emoji\voyager7.exe')
        vm.push_dir('build/sidecar/fonts', r'C:\v7\emoji\fonts')
        for name in ['probe.exe', 'task.xml', 'run.cmd', 'emoji.vt']:
            vm.push(str(OUT / name), 'C:\\v7\\emoji\\' + name)
        vm.run(r'icacls C:\v7\emoji /grant Sal:F /t')
        code, out, err = vm.run(r'C:\v7\emoji\run.cmd', 60)
        print(domain, code, out, err, flush=True)
        vm.run('schtasks /delete /tn Voyager7Emoji /f')
        for name in ['desktop.log', 'memory-idle.txt', 'memory-emoji.txt', 'stats.bin.emoji.txt', 'stats.bin.sequence.txt', 'stats.bin.bmp']:
            vm.pull('C:\\v7\\emoji\\' + name, str(OUT / (domain + '-' + name)))
        print((OUT / (domain + '-desktop.log')).read_text(), flush=True)
        if code:
            raise SystemExit(code)


if __name__ == '__main__':
    if '--guest' in sys.argv:
        guests()
    else:
        prepare()
        subprocess.run(['flock', 'build/vm.lock', 'python3', __file__, '--guest'], check=True)
