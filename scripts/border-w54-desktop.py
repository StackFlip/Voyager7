#!/usr/bin/env python3
"""Win10 DWM border differential probe. Run under flock build/vm.lock.

Usage: WIN7VM_DOMAIN=win10 python3 scripts/border-w54-desktop.py LABEL [EXE]
Requires the interactive Sal session and installed Windows Terminal. No installed
Voyager7 files or Windows Terminal settings are modified.
"""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import time

spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
assert os.environ.get('WIN7VM_DOMAIN') == 'win10'
base = Path('build/border-w54')
out = base / (sys.argv[1] if len(sys.argv) > 1 else 'after')
out.mkdir(parents=True, exist_ok=True)
exe = sys.argv[2] if len(sys.argv) > 2 else 'target/x86_64-pc-windows-gnu/release/voyager7.exe'
for domain in ['win7', 'win10']:
    state = subprocess.check_output(['virsh', '-c', 'qemu:///system', 'domstate', domain, '--reason'], text=True)
    if not state.startswith('running'):
        raise SystemExit(f'STOP {domain}: {state}; no reset attempted')
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT3M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\border-w54\probe.ps1 &gt; C:\v7\border-w54\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\border-w54\done.txt</Arguments></Exec></Actions></Task>'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
vm.run(r'if not exist C:\v7\border-w54 mkdir C:\v7\border-w54')
for local, remote in [('scripts/border-w54-desktop.ps1', 'probe.ps1'), (str(base / 'task.xml'), 'task.xml'), (exe, 'voyager7.exe')]:
    vm.push(local, 'C:\\v7\\border-w54\\' + remote)
vm.run(r'del /q C:\v7\border-w54\done.txt C:\v7\border-w54\error.txt C:\v7\border-w54\metrics.json')
try:
    print(vm.run(r'schtasks /create /tn Voyager7BorderW54 /xml C:\v7\border-w54\task.xml /f'), flush=True)
    print(vm.run(r'schtasks /run /tn Voyager7BorderW54'), flush=True)
    for _ in range(120):
        time.sleep(1)
        _, done, _ = vm.run(r'if exist C:\v7\border-w54\done.txt echo DONE')
        if 'DONE' in done:
            break
    else:
        raise SystemExit('Probe timed out')
    _, stdout, _ = vm.run(r'type C:\v7\border-w54\stdout.txt')
    (out / 'stdout.txt').write_text(stdout)
    _, error, _ = vm.run(r'if exist C:\v7\border-w54\error.txt type C:\v7\border-w54\error.txt')
    if error.strip():
        raise SystemExit(error)
    vm.pull(r'C:\v7\border-w54\metrics.json', str(out / 'metrics.json'))
    for row in json.loads((out / 'metrics.json').read_text(encoding='utf-8-sig')):
        name = row['name'] + '.png'
        vm.pull('C:\\v7\\border-w54\\' + name, str(out / name))
finally:
    vm.run(r'schtasks /delete /tn Voyager7BorderW54 /f')
print(out, flush=True)
