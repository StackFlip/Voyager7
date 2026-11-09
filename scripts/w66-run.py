#!/usr/bin/env python3
"""W66: run a PowerShell probe on a QEMU guest's interactive desktop and pull its outputs.
Run under `flock build/vm.lock` in the dev shell:
  scripts/w66-run.py DOMAIN SCRIPT.ps1 OUTDIR [EXE] [-- extra ps args]
The script runs as the interactive scheduled task Voyager7W66 from C:\\v7\\w66 and writes
C:\\v7\\w66\\acceptance.txt; every line `SHOT name ...` is pulled as name.png into OUTDIR.
EXE (optional) is pushed as C:\\v7\\w66\\voyager7.exe with the ConPTY sidecar.
W66_RUNLEVEL=HighestAvailable runs it elevated (W68: the administrator shield present).
"""
import importlib.util
import os
import pathlib
import sys
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
argv = sys.argv[1:]
extra = ''
if '--' in argv:
    extra = ' '.join(argv[argv.index('--') + 1:])
    argv = argv[:argv.index('--')]
domain, script, out = argv[0], argv[1], pathlib.Path(argv[2])
exe = argv[3] if len(argv) > 3 else None
out.mkdir(parents=True, exist_ok=True)
vm.DOM = domain
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LEVEL</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT20M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w66\probe.ps1 EXTRA &gt; C:\v7\w66\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w66\done.txt</Arguments></Exec></Actions></Task>
'''.replace('LEVEL', os.environ.get('W66_RUNLEVEL', 'LeastPrivilege')).replace('EXTRA', extra.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;'))
(out / 'task.xml').write_text(xml, encoding='utf-16')
cleanup = r"Get-Process | Where-Object { $_.Path -like 'C:\v7\w66\*' } | Stop-Process -Force"
(out / 'cleanup.ps1').write_text(cleanup)
vm.run(r'if not exist C:\v7\w66 mkdir C:\v7\w66')
vm.run(r'del /q C:\v7\w66\acceptance.txt C:\v7\w66\done.txt C:\v7\w66\*.png C:\v7\w66\stdout.txt')
vm.push(script, r'C:\v7\w66\probe.ps1')
vm.push(str(out / 'task.xml'), r'C:\v7\w66\task.xml')
vm.push(str(out / 'cleanup.ps1'), r'C:\v7\w66\cleanup.ps1')
if exe:
    vm.push(exe, r'C:\v7\w66\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w66\\' + name)
failed = True
try:
    vm.run(r'schtasks /create /tn Voyager7W66 /xml C:\v7\w66\task.xml /f')
    vm.run(r'schtasks /run /tn Voyager7W66')
    for attempt in range(1200):
        time.sleep(1)
        _, done, _ = vm.run(r'if exist C:\v7\w66\done.txt echo DONE')
        if 'DONE' in done:
            break
    _, report, _ = vm.run(r'type C:\v7\w66\acceptance.txt')
    _, stdout, _ = vm.run(r'type C:\v7\w66\stdout.txt')
    print(report, flush=True)
    if stdout.strip():
        print('STDOUT:', stdout, flush=True)
    failed = 'RESULT PASS' not in report
    (out / f'{domain}-acceptance.txt').write_text(report)
    for line in report.splitlines():
        if line.startswith('SHOT '):
            name = line.split()[1]
            vm.pull('C:\\v7\\w66\\' + name + '.png', str(out / f'{domain}-{name}.png'))
finally:
    vm.run(r'schtasks /delete /tn Voyager7W66 /f')
    vm.run(r'powershell -NoProfile -ExecutionPolicy Bypass -File C:\v7\w66\cleanup.ps1')
raise SystemExit(int(failed))
