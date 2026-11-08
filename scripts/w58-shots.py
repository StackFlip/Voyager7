#!/usr/bin/env python3
"""W58 icon, shield and launch checks on the QEMU desktops (interactive session).

Run from the repo root inside `nix develop`, under `flock build/vm.lock`:
  WIN7VM_DOMAIN is set per domain by this script.
  scripts/w58-shots.py PHASE [win7|win10 ...]
Phases (scripts/w58-shots.ps1): stale, install, windows, startmenu, launch,
launch-elevated (runs the task at the highest level, without a prompt), uninstall.
Inputs from build/w58/vm: setup.exe and setup-old.exe (acceptance-ID setups),
stub.exe (the acceptance stub) and voyager7-new.exe.
"""
import importlib.util
import pathlib
import sys
import time

spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
local = pathlib.Path('build/w58/vm')
phase = sys.argv[1]
domains = sys.argv[2:] or ['win7', 'win10']
level = 'HighestAvailable' if phase == 'launch-elevated' else 'LeastPrivilege'
xml = rf'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{level}</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT6M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w58\shots.ps1 -phase {phase} &gt; C:\v7\w58\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w58\done.txt</Arguments></Exec></Actions></Task>
'''
(local / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in domains:
    vm.DOM = domain
    out = local / domain
    out.mkdir(parents=True, exist_ok=True)
    vm.run(r'if not exist C:\v7\w58\shots mkdir C:\v7\w58\shots')
    vm.run(r'if not exist C:\v7\w58\files mkdir C:\v7\w58\files')
    vm.run(r'del /q C:\v7\w58\done.txt C:\v7\w58\shots\*.png')
    vm.push('scripts/w58-shots.ps1', r'C:\v7\w58\shots.ps1')
    vm.push(str(local / 'task.xml'), r'C:\v7\w58\task.xml')
    if phase in ('stale', 'install', 'startmenu', 'startmenu-upgrade'):
        for name in ['setup.exe', 'setup-old.exe', 'stub.exe', 'voyager7-new.exe']:
            vm.push(str(local / name), 'C:\\v7\\w58\\' + name)
        vm.push(str(local / 'setup.exe'), r'C:\v7\w58\files\Voyager7-Setup.exe')
    try:
        if phase == 'uninstall':
            print(vm.run(r'if exist C:\v7\w58\app\uninstall.exe C:\v7\w58\app\uninstall.exe /S /D=C:\v7\w58\app'))
        print(vm.run(r'schtasks /create /tn Voyager7W58 /xml C:\v7\w58\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7W58'), flush=True)
        for attempt in range(360):
            time.sleep(1)
            _, done, _ = vm.run(r'if exist C:\v7\w58\done.txt echo DONE')
            if 'DONE' in done:
                break
        _, report, _ = vm.run('type C:\\v7\\w58\\report-' + phase + '.txt')
        print(domain, report, flush=True)
        print(vm.run(r'type C:\v7\w58\stdout.txt')[1], flush=True)
        (out / f'report-{phase}.txt').write_text(report)
        failed |= 'RESULT PASS' not in report
        for line in report.splitlines():
            if line.startswith('SHOT '):
                name = line[5:].strip()
                vm.pull('C:\\v7\\w58\\shots\\' + name + '.png', str(out / f'{name}.png'))
    finally:
        vm.run(r'schtasks /delete /tn Voyager7W58 /f')
raise SystemExit(int(failed))
