#!/usr/bin/env python3
"""Opt-in native desktop acceptance. Run under flock build/vm.lock in the dev shell."""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path('build/w61/' + __import__('sys').argv[1])
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w61\desktop.ps1 &gt; C:\v7\w61\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w61\done.txt</Arguments></Exec></Actions></Task>
'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in (__import__('sys').argv[2:] or ['win7', 'win10']):
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\w61 mkdir C:\v7\w61')
    vm.run(r'del /q C:\v7\w61\acceptance.txt C:\v7\w61\done.txt')
    probe = pathlib.Path('scripts/w61-shots.ps1').read_text(encoding='utf-8-sig').replace("[string]$exe='after.exe'", "[string]$exe='voyager7.exe'")
    if __import__('sys').argv[1].endswith('classic'):
        probe = probe.replace('$classic=$false', '$classic=$true')
    (base / 'desktop.ps1').write_text(probe, encoding='utf-8-sig')
    vm.push(str(base / 'desktop.ps1'), r'C:\v7\w61\desktop.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\w61\task.xml')
    vm.push('build/w61/' + __import__('sys').argv[1] + '.exe', r'C:\v7\w61\voyager7.exe')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7-console.exe', r'C:\v7\w61\voyager7.com')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w61\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7W61 /xml C:\v7\w61\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7W61'), flush=True)
        report = ''
        for attempt in range(240):
            time.sleep(1)
            _, report, _ = vm.run(r'type C:\v7\w61\acceptance.txt')
            if attempt % 10 == 0: print(report[-2000:], flush=True)
            _, done, _ = vm.run(r'if exist C:\v7\w61\done.txt echo DONE')
            if 'RESULT ' in report or 'DONE' in done:
                _, report, _ = vm.run(r'type C:\v7\w61\acceptance.txt')
                print(vm.run(r'type C:\v7\w61\stdout.txt'), flush=True)
                break
        print(report, flush=True)
        failed |= 'RESULT PASS' not in report
        # RESULT is written before PowerShell's finally block restores the theme.
        # Wait for cmd to close redirected stdout before pulling it through QGA.
        for _ in range(30):
            _, done, _ = vm.run(r'if exist C:\v7\w61\done.txt echo DONE')
            if 'DONE' in done:
                break
            time.sleep(1)
        (base / (domain + '-acceptance.txt')).write_text(report)
        names = ['stdout.txt', 'system-cmd-keys.txt', 'bundled-cmd-keys.txt', 'system-pwsh-keys.txt', 'bundled-pwsh-keys.txt'] + [line.split()[1] + '.png' for line in report.splitlines() if line.startswith('SHOT ')]
        if domain == 'win10': names += [p + '-' + sh + '-input.bin' for p in ['system', 'bundled'] for sh in ['cmd', 'pwsh']]
        if domain == 'win10': names += [p + '-' + sh + '-' + stage + '.' + suffix for p in ['system', 'bundled'] for sh in ['cmd', 'pwsh'] for stage in ['cleared', 'typing', 'reset-executed'] for suffix in ['vt.txt', 'screen.txt']]
        for name in names:
            try:
                vm.pull('C:\\v7\\w61\\' + name, str(base / (domain + '-' + name)))
            except BaseException as error:
                print(error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7W61 /f')
raise SystemExit(int(failed))
