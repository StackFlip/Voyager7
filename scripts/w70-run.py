#!/usr/bin/env python3
"""W70 (from w68-run.py): run a PowerShell probe on a QEMU guest's interactive desktop,
elevated or not, and pull its outputs. Run under `flock build/vm.lock` in the dev shell:
  scripts/w70-run.py DOMAIN SCRIPT.ps1 OUTDIR [EXE|-] [--elevated] [--keep] [-- extra ps args]
The script runs as the interactive scheduled task Voyager7W70 for the user Sal from
C:\\v7\\w70, RunLevel HighestAvailable with --elevated (a full administrator token) or
LeastPrivilege (the filtered token), and writes C:\\v7\\w70\\acceptance.txt; every line
`SHOT name ...` is pulled as name.png into OUTDIR. EXE (optional, "-" for none) is pushed
as C:\\v7\\w70\\voyager7.exe with the ConPTY sidecar. --keep leaves processes the probe
started running (the IPC steps); the last step runs without it and cleans up.
"""
import importlib.util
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
elevated = '--elevated' in argv
keep = '--keep' in argv
argv = [a for a in argv if a not in ('--elevated', '--keep')]
domain, script, out = argv[0], argv[1], pathlib.Path(argv[2])
exe = argv[3] if len(argv) > 3 and argv[3] != '-' else None
out.mkdir(parents=True, exist_ok=True)
vm.DOM = domain
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LEVEL</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT45M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w70\probe.ps1 EXTRA &gt; C:\v7\w70\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w70\done.txt</Arguments></Exec></Actions></Task>
'''.replace('LEVEL', 'HighestAvailable' if elevated else 'LeastPrivilege').replace('EXTRA', extra.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;'))
(out / 'task.xml').write_text(xml, encoding='utf-16')
# PowerShell through the Windows 7 guest agent returns without running, so the
# cleanup is a batch file: wmic ends every process started from C:\v7\w70.
cleanup = "@wmic process where \"ExecutablePath like 'C:\\\\v7\\\\w70\\\\%%'\" call terminate\r\n"
(out / 'cleanup.cmd').write_text(cleanup, newline='')
vm.run(r'if not exist C:\v7\w70 mkdir C:\v7\w70')
vm.run(r'del /q C:\v7\w70\acceptance.txt C:\v7\w70\done.txt C:\v7\w70\*.png C:\v7\w70\stdout.txt')
vm.push(script, r'C:\v7\w70\probe.ps1')
vm.push(str(out / 'task.xml'), r'C:\v7\w70\task.xml')
vm.push(str(out / 'cleanup.cmd'), r'C:\v7\w70\cleanup.cmd')
if exe:
    vm.push(exe, r'C:\v7\w70\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\w70\\' + name)
failed = True
try:
    vm.run(r'schtasks /create /tn Voyager7W70 /xml C:\v7\w70\task.xml /f')
    vm.run(r'schtasks /run /tn Voyager7W70')
    for attempt in range(2700):
        time.sleep(1)
        _, done, _ = vm.run(r'if exist C:\v7\w70\done.txt echo DONE')
        if 'DONE' in done:
            break
    _, report, _ = vm.run(r'type C:\v7\w70\acceptance.txt')
    _, stdout, _ = vm.run(r'type C:\v7\w70\stdout.txt')
    print(report, flush=True)
    if stdout.strip():
        print('STDOUT:', stdout, flush=True)
    failed = 'RESULT PASS' not in report
    (out / f'{domain}-acceptance.txt').write_text(report)
    for line in report.splitlines():
        if line.startswith('SHOT '):
            name = line.split()[1]
            vm.pull('C:\\v7\\w70\\' + name + '.png', str(out / f'{domain}-{name}.png'))
finally:
    vm.run(r'schtasks /delete /tn Voyager7W70 /f')
    if not keep:
        vm.run(r'C:\v7\w70\cleanup.cmd')
raise SystemExit(int(failed))
