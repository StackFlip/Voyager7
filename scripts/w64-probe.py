#!/usr/bin/env python3
"""W64 title-bar ☰ states, strip-flash burst and Win10 focus-ring probe on the QEMU desktops.
Run under `flock build/vm.lock` in the dev shell:
  scripts/w64-probe.py TAG EXE [win7|win10 ...]
TAG names the output directory build/w64/raw/TAG; EXE is the voyager7.exe to test.
"""
import importlib.util
import pathlib
import sys
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
tag, exe = sys.argv[1], sys.argv[2]
domains = sys.argv[3:] or ['win7', 'win10']
base = pathlib.Path('build/w64/raw') / tag
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT15M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w64\probe.ps1 -tag TAG &gt; C:\v7\w64\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w64\done.txt</Arguments></Exec></Actions></Task>
'''.replace('TAG', tag)
(base / 'task.xml').write_text(xml, encoding='utf-16')
cleanup = r"Get-Process | Where-Object { $_.Path -like 'C:\v7\w64\*' } | Stop-Process -Force"
(base / 'cleanup.ps1').write_text(cleanup)
failed = False
for domain in domains:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\w64 mkdir C:\v7\w64')
    vm.run(r'del /q C:\v7\w64\acceptance.txt C:\v7\w64\done.txt C:\v7\w64\*.png')
    vm.push('scripts/w64-probe.ps1', r'C:\v7\w64\probe.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\w64\task.xml')
    vm.push(str(base / 'cleanup.ps1'), r'C:\v7\w64\cleanup.ps1')
    vm.push(exe, r'C:\v7\w64\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w64\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7W64 /xml C:\v7\w64\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7W64'), flush=True)
        for attempt in range(900):
            time.sleep(1)
            _, done, _ = vm.run(r'if exist C:\v7\w64\done.txt echo DONE')
            if 'DONE' in done:
                break
        _, report, _ = vm.run(r'type C:\v7\w64\acceptance.txt')
        print(report, flush=True)
        print(vm.run(r'type C:\v7\w64\stdout.txt'), flush=True)
        failed |= 'RESULT PASS' not in report
        (base / f'{domain}-acceptance.txt').write_text(report)
        for line in report.splitlines():
            if line.startswith('SHOT '):
                name = line.split()[1]
                vm.pull('C:\\v7\\w64\\' + name + '.png', str(base / f'{domain}-{name}.png'))
    finally:
        vm.run(r'schtasks /delete /tn Voyager7W64 /f')
        vm.run(r'powershell -NoProfile -ExecutionPolicy Bypass -File C:\v7\w64\cleanup.ps1')
raise SystemExit(int(failed))
