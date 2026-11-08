#!/usr/bin/env python3
"""W56 design screenshots on both QEMU desktops. Run under flock build/vm.lock in the dev shell.

Usage: design-w56-shots.py [--baseline] [win7|win10 ...]
--baseline runs the saved HEAD executable for the Inspector "before" shot only.
"""
import importlib.util
import pathlib
import sys
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path('build/design-w56')
base.mkdir(parents=True, exist_ok=True)
args = sys.argv[1:]
baseline = '--baseline' in args
domains = [a for a in args if not a.startswith('--')] or ['win7', 'win10']
exe, mode = ('before.exe', 'before') if baseline else ('voyager7.exe', 'all')
xml = rf'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\design-w56\shots.ps1 -exe {exe} -mode {mode} &gt; C:\v7\design-w56\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\design-w56\done.txt</Arguments></Exec></Actions></Task>
'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in domains:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\design-w56 mkdir C:\v7\design-w56')
    vm.run(r'del /q C:\v7\design-w56\acceptance.txt C:\v7\design-w56\done.txt C:\v7\design-w56\*.png')
    vm.push('scripts/design-w56-shots.ps1', r'C:\v7\design-w56\shots.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\design-w56\task.xml')
    vm.push('scripts/design-w56-cleanup.ps1', r'C:\v7\design-w56\cleanup.ps1')
    if baseline:
        vm.push(str(base / 'baseline-voyager7.exe'), r'C:\v7\design-w56\before.exe')
    else:
        vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\design-w56\voyager7.exe')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7-console.exe', r'C:\v7\design-w56\voyager7.com')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\design-w56\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7DesignW56 /xml C:\v7\design-w56\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7DesignW56'), flush=True)
        report = ''
        for attempt in range(300):
            time.sleep(1)
            _, done, _ = vm.run(r'if exist C:\v7\design-w56\done.txt echo DONE')
            if 'DONE' in done:
                break
        _, report, _ = vm.run(r'type C:\v7\design-w56\acceptance.txt')
        print(report, flush=True)
        print(vm.run(r'type C:\v7\design-w56\stdout.txt'), flush=True)
        failed |= 'RESULT PASS' not in report
        (base / (domain + ('-before' if baseline else '') + '-acceptance.txt')).write_text(report)
        for line in report.splitlines():
            if line.startswith('SHOT '):
                name = line[5:].strip()
                vm.pull('C:\\v7\\design-w56\\' + name + '.png', str(base / f'{domain}-{name}.png'))
    finally:
        vm.run(r'schtasks /delete /tn Voyager7DesignW56 /f')
        # Only this run's copies; never the owner's installed Voyager7.
        vm.run(r'powershell -NoProfile -ExecutionPolicy Bypass -File C:\v7\design-w56\cleanup.ps1')
raise SystemExit(int(failed))
