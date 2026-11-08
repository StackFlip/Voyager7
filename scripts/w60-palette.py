#!/usr/bin/env python3
"""W60 palette-card acceptance on the QEMU guests. Run under flock build/vm.lock:
  WIN7VM_DOMAIN=win7 flock build/vm.lock python3 scripts/w60-palette.py basic win7
  WIN7VM_DOMAIN=win7 flock build/vm.lock python3 scripts/w60-palette.py classic win7
  WIN7VM_DOMAIN=win10 flock build/vm.lock python3 scripts/w60-palette.py modern win10
Pushes the packaged build to C:\\v7\\w60, runs w60-palette.ps1 as the interactive
user through a scheduled task, pulls captures to build/w60/vm/<stage>/.
Every launch uses --class=W60, so the owner's running Voyager7 is never reused.
"""
import importlib.util
import pathlib
import sys
import subprocess
import time

spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
stage = sys.argv[1]
base = pathlib.Path('build/w60/vm/' + stage)
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w60\palette.ps1 &gt; C:\v7\w60\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w60\done.txt</Arguments></Exec></Actions></Task>
'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in sys.argv[2:] or ['win7', 'win10']:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\w60 mkdir C:\v7\w60')
    vm.run(r'del /q C:\v7\w60\*.png C:\v7\w60\hold-*.txt C:\v7\w60\acceptance.txt C:\v7\w60\done.txt C:\v7\w60\stdout.txt')
    probe = pathlib.Path('scripts/w60-palette.ps1').read_text(encoding='utf-8-sig')
    if stage == 'classic':
        probe = probe.replace('$classic=$false', '$classic=$true')
    if stage.startswith('compare'):
        probe = probe.replace("$mode='full'", "$mode='compare'")
    (base / 'palette.ps1').write_text(probe, encoding='utf-8-sig')
    vm.push(str(base / 'palette.ps1'), r'C:\v7\w60\palette.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\w60\task.xml')
    # compare-before runs W59's palette build (build/w59/after.exe) for a baseline.
    exe = 'build/w59/after.exe' if stage == 'compare-before' else 'build/w60/after.exe'
    vm.push(exe, r'C:\v7\w60\voyager7.exe')
    vm.push('build/w60/after-console.exe', r'C:\v7\w60\voyager7.com')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w60\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7W60 /xml C:\v7\w60\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7W60'), flush=True)
        report = ''
        held = set()
        for attempt in range(400):
            time.sleep(0.5)
            _, done, _ = vm.run(r'if exist C:\v7\w60\done.txt echo DONE')
            if 'DONE' in done:
                break
            # The probe holds the open palette for a few seconds: dump the guest's
            # real framebuffer, which shows what is on screen without any capture API.
            _, holds, _ = vm.run(r'dir /b C:\v7\w60\hold-*.txt')
            for hold in holds.split():
                if hold.startswith('hold-') and hold not in held:
                    held.add(hold)
                    theme = hold[5:-4]
                    subprocess.run(['virsh', '-c', vm.URI, 'screenshot', domain,
                                    str(base.resolve() / f'{domain}-screendump-{theme}.png')], check=False)
        _, report, _ = vm.run(r'type C:\v7\w60\acceptance.txt')
        print(report, flush=True)
        print(vm.run(r'type C:\v7\w60\stdout.txt')[1][-3000:], flush=True)
        failed |= 'RESULT PASS' not in report
        _, listing, _ = vm.run(r'dir /b C:\v7\w60\*.png')
        for name in ['acceptance.txt', 'stdout.txt'] + listing.split():
            try:
                vm.pull('C:\\v7\\w60\\' + name, str(base / (domain + '-' + name)))
            except BaseException as error:  # noqa: BLE001 - keep pulling the rest
                print(error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7W60 /f')
        # The probe closes its own windows; list what still runs from C:\v7\w60.
        _, running, _ = vm.run('powershell -NoProfile -Command Get-Process voyager7 ^| Select-Object Id,Path ^| Format-Table -HideTableHeaders')
        print('voyager7 processes after the run:', running.strip(), flush=True)
raise SystemExit(int(failed))
