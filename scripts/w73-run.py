#!/usr/bin/env python3
"""W73 (from w71-run.py): notice-banner hover flicker A/B on a QEMU guest's
interactive desktop. Run under `flock build/vm.lock` in the main checkout:
  WIN7VM_DOMAIN=win7 scripts/w73-run.py DOMAIN OUTDIR OLD.exe NEW.exe [-- extra ps args]
Pushes scripts/w73-probe.ps1 and both builds (each with the ConPTY sidecar) to
C:\\v7\\w73\\{old,new}, runs the probe as the interactive scheduled task Voyager7W73
for the user Sal (LeastPrivilege), pulls acceptance.txt and every `SHOT name` PNG,
then deletes the task and ends every process started from C:\\v7\\w73.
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
domain, out, old, new = argv[0], pathlib.Path(argv[1]), argv[2], argv[3]
out.mkdir(parents=True, exist_ok=True)
vm.DOM = domain
B = 'C:\\v7\\w73'
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT30M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\w73\probe.ps1 EXTRA &gt; C:\v7\w73\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\w73\done.txt</Arguments></Exec></Actions></Task>
'''.replace('EXTRA', extra.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;'))
(out / 'task.xml').write_text(xml, encoding='utf-16')
cleanup = "@wmic process where \"ExecutablePath like 'C:\\\\v7\\\\w73\\\\%%'\" call terminate\r\n"
(out / 'cleanup.cmd').write_text(cleanup, newline='')
vm.run(r'if not exist C:\v7 mkdir C:\v7')
vm.run(r'if not exist C:\v7\w73 mkdir C:\v7\w73')
vm.run(r'if not exist C:\v7\w73\old mkdir C:\v7\w73\old')
vm.run(r'if not exist C:\v7\w73\new mkdir C:\v7\w73\new')
vm.run(r'del /q C:\v7\w73\acceptance.txt C:\v7\w73\done.txt C:\v7\w73\*.png C:\v7\w73\stdout.txt')
vm.push('scripts/w73-probe.ps1', B + r'\probe.ps1')
vm.push(str(out / 'task.xml'), B + r'\task.xml')
vm.push(str(out / 'cleanup.cmd'), B + r'\cleanup.cmd')
for name, exe in (('old', old), ('new', new)):
    vm.push(exe, f'{B}\\{name}\\voyager7.exe')
    for dll in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + dll, f'{B}\\{name}\\{dll}')
failed = True
try:
    vm.run(r'schtasks /create /tn Voyager7W73 /xml C:\v7\w73\task.xml /f')
    vm.run(r'schtasks /run /tn Voyager7W73')
    for attempt in range(1800):
        time.sleep(1)
        _, done, _ = vm.run(r'if exist C:\v7\w73\done.txt echo DONE')
        if 'DONE' in done:
            break
    _, report, _ = vm.run(r'type C:\v7\w73\acceptance.txt')
    _, stdout, _ = vm.run(r'type C:\v7\w73\stdout.txt')
    print(report, flush=True)
    if stdout.strip():
        print('STDOUT:', stdout, flush=True)
    failed = 'RESULT PASS' not in report
    (out / f'{domain}-acceptance.txt').write_text(report)
    for line in report.splitlines():
        if line.startswith('SHOT '):
            name = line.split()[1]
            vm.pull(f'{B}\\{name}.png', str(out / f'{domain}-{name}.png'))
finally:
    vm.run(r'schtasks /delete /tn Voyager7W73 /f')
    vm.run(r'C:\v7\w73\cleanup.cmd')
raise SystemExit(int(failed))
