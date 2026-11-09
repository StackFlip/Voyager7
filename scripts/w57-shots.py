#!/usr/bin/env python3
"""W57 title-bar menu, Alt/F10 focus, access keys and label screenshots on the QEMU desktops.
Run under `flock build/vm.lock` in the dev shell: scripts/w57-shots.py [win7|win10 ...]
W57_EXE overrides the executable. W57_RUNLEVEL defaults to LeastPrivilege; HighestAvailable permits focus attachment
when the guest has an elevated foreground window.
"""
import importlib.util
import pathlib
import sys
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path(__import__('os').environ.get('W57_OUT', 'build/w57/raw'))
base.mkdir(parents=True, exist_ok=True)
domains = [a for a in sys.argv[1:] if not a.startswith('--')] or ['win7', 'win10']
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT10M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w57\shots.ps1 &gt; C:\v7\w57\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w57\done.txt</Arguments></Exec></Actions></Task>
'''
xml = xml.replace('LeastPrivilege', __import__('os').environ.get('W57_RUNLEVEL', 'LeastPrivilege'))
(base / 'task.xml').write_text(xml, encoding='utf-16')
cleanup = r"Get-Process | Where-Object { $_.Path -like 'C:\v7\w57\*' } | Stop-Process -Force"
(base / 'cleanup.ps1').write_text(cleanup)
failed = False
for domain in domains:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\w57 mkdir C:\v7\w57')
    vm.run(r'del /q C:\v7\w57\acceptance.txt C:\v7\w57\done.txt C:\v7\w57\*.png')
    vm.push(__import__('os').environ.get('W57_PS','scripts/w57-shots.ps1'), r'C:\v7\w57\shots.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\w57\task.xml')
    vm.push(str(base / 'cleanup.ps1'), r'C:\v7\w57\cleanup.ps1')
    vm.push(__import__('os').environ.get('W57_EXE', 'target/x86_64-pc-windows-gnu/release/voyager7.exe'), r'C:\v7\w57\voyager7.exe')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7-console.exe', r'C:\v7\w57\voyager7.com')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w57\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7W57 /xml C:\v7\w57\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7W57'), flush=True)
        for attempt in range(600):
            time.sleep(1)
            _, done, _ = vm.run(r'if exist C:\v7\w57\done.txt echo DONE')
            if 'DONE' in done:
                break
        _, report, _ = vm.run(r'type C:\v7\w57\acceptance.txt')
        print(report, flush=True)
        print(vm.run(r'type C:\v7\w57\stdout.txt'), flush=True)
        failed |= 'RESULT PASS' not in report
        (base / f'{domain}-acceptance.txt').write_text(report)
        for line in report.splitlines():
            if line.startswith('SHOT '):
                name = line.split()[1]
                vm.pull('C:\\v7\\w57\\' + name + '.png', str(base / f'{domain}-{name}.png'))
    finally:
        vm.run(r'schtasks /delete /tn Voyager7W57 /f')
        vm.run(r'powershell -NoProfile -ExecutionPolicy Bypass -File C:\v7\w57\cleanup.ps1')
raise SystemExit(int(failed))
