#!/usr/bin/env python3
"""W62 owner-drawn app menu and Ctrl+Alt+, probe on the QEMU desktops.
Run under `flock build/vm.lock` in the dev shell: scripts/w62-menu.py [win7|win10 ...] [--menu-only|--altgr-only]
The guest script asks for real PS/2 key chords (AltGr) with WAITKEYS lines; this
driver sends them with `virsh send-key` and acknowledges through the guest agent.
W62_EXE/W62_PS override the executable/script; W62_RUNLEVEL defaults to LeastPrivilege.
Use HighestAvailable when an elevated foreground window prevents focus attachment.
"""
import importlib.util
import os
import pathlib
import subprocess
import sys
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path(os.environ.get('W62_OUT', 'build/w62/raw'))
base.mkdir(parents=True, exist_ok=True)
domains = [a for a in sys.argv[1:] if not a.startswith('--')] or ['win7', 'win10']
mode = 'altgr' if '--altgr-only' in sys.argv else ('menu' if '--menu-only' in sys.argv else 'all')
uri = os.environ.get('WIN7VM_URI', 'qemu:///system')
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT15M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w62\menu.ps1 MODE &gt; C:\v7\w62\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w62\done.txt</Arguments></Exec></Actions></Task>
'''.replace('MODE', mode)
xml = xml.replace('LeastPrivilege', os.environ.get('W62_RUNLEVEL', 'LeastPrivilege'))
(base / 'task.xml').write_text(xml, encoding='utf-16')
cleanup = r"Get-Process | Where-Object { $_.Path -like 'C:\v7\w62\*' } | Stop-Process -Force"
(base / 'cleanup.ps1').write_text(cleanup)
failed = False
for domain in domains:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\w62 mkdir C:\v7\w62')
    vm.run(r'del /q C:\v7\w62\acceptance.txt C:\v7\w62\done.txt C:\v7\w62\*.png C:\v7\w62\keys-*.done')
    vm.push(os.environ.get('W62_PS', 'scripts/w62-menu.ps1'), r'C:\v7\w62\menu.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\w62\task.xml')
    vm.push(str(base / 'cleanup.ps1'), r'C:\v7\w62\cleanup.ps1')
    vm.push(os.environ.get('W62_EXE', 'target/x86_64-pc-windows-gnu/release/voyager7.exe'), r'C:\v7\w62\voyager7.exe')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7-console.exe', r'C:\v7\w62\voyager7.com')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w62\\' + name)
    handled = set()
    try:
        print(vm.run(r'schtasks /create /tn Voyager7W62 /xml C:\v7\w62\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7W62'), flush=True)
        for attempt in range(900):
            time.sleep(1)
            _, done, _ = vm.run(r'if exist C:\v7\w62\done.txt echo DONE')
            if 'DONE' in done:
                break
            # Read through the guest agent rather than spawning `type`, whose
            # read handle can deny the PowerShell reporter's append access.
            live_report = base / f'{domain}-live.txt'
            try:
                vm.pull(r'C:\v7\w62\acceptance.txt', str(live_report))
            except SystemExit as error:
                if 'guest-file-open' not in str(error):
                    raise
                continue  # The report may not exist yet during task startup.
            report = live_report.read_text(errors='replace')
            for line in report.splitlines():
                if line.startswith('WAITKEYS ') and line not in handled:
                    handled.add(line)
                    _, name, *keys = line.split()
                    result = subprocess.run(['virsh', '-c', uri, 'send-key', domain, '--holdtime', '120', *keys],
                                            capture_output=True, text=True)
                    print('send-key', name, keys, result.returncode, result.stderr.strip(), flush=True)
                    vm.run('echo done > C:\\v7\\w62\\keys-%s.done' % name)
        _, report, _ = vm.run(r'type C:\v7\w62\acceptance.txt')
        print(report, flush=True)
        print(vm.run(r'type C:\v7\w62\stdout.txt'), flush=True)
        failed |= 'RESULT PASS' not in report
        (base / f'{domain}-acceptance.txt').write_text(report)
        for line in report.splitlines():
            if line.startswith('SHOT '):
                name = line.split()[1]
                vm.pull('C:\\v7\\w62\\' + name + '.png', str(base / f'{domain}-{name}.png'))
    finally:
        vm.run(r'schtasks /delete /tn Voyager7W62 /f')
        vm.run(r'powershell -NoProfile -ExecutionPolicy Bypass -File C:\v7\w62\cleanup.ps1')
raise SystemExit(int(failed))
