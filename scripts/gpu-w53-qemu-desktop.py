#!/usr/bin/env python3
"""Win10 ConPTY recovery and mouse acceptance. Caller holds build/vm.lock."""
import importlib.util
import pathlib
import subprocess
import time
import json
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
vm.DOM = 'win10'
base = pathlib.Path('build/w51-w53-release')
base.mkdir(parents=True, exist_ok=True)
guest = r'C:\v7\w53-qemu'
xml = '''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT6M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\\v7\\w53-qemu\\desktop.ps1 &gt; C:\\v7\\w53-qemu\\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\\v7\\w53-qemu\\done.txt</Arguments></Exec></Actions></Task>
'''
(base / 'w53-task.xml').write_text(xml, encoding='utf-16')
def guard():
    r = subprocess.run(['virsh', '-c', vm.URI, 'qemu-monitor-command', 'win10', '{"execute":"query-status"}'],capture_output=True,text=True,check=True)
    state = json.loads(r.stdout)['return']['status']
    if state != 'running':
        raise SystemExit(f'STOP: win10 state={state}; no reset attempted')
guard()
vm.run(f'if not exist {guest} mkdir {guest}')
vm.run(f'del /q {guest}\\*.txt {guest}\\*.png {guest}\\*.bmp')
vm.push('scripts/gpu-w53-qemu-desktop.ps1', guest + r'\desktop.ps1')
vm.push(str(base / 'w53-task.xml'), guest + r'\task.xml')
vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', guest + r'\voyager7.exe')
for name in ['conpty.dll', 'OpenConsole.exe']:
    vm.push('build/sidecar/conpty/' + name, guest + '\\' + name)
try:
    print(vm.run(f'schtasks /create /tn Voyager7W53Qemu /xml {guest}\\task.xml /f'),flush=True)
    print(vm.run('schtasks /run /tn Voyager7W53Qemu'),flush=True)
    for attempt in range(360):
        time.sleep(1)
        if attempt % 10 == 0: guard()
        _, done, _ = vm.run(f'if exist {guest}\\done.txt echo DONE')
        if 'DONE' in done: break
    _, report, _ = vm.run(f'type {guest}\\acceptance.txt')
    print(report,flush=True)
    print(vm.run(f'type {guest}\\stdout.txt'),flush=True)
    _, listing, _ = vm.run(f'dir /b {guest}')
    for name in listing.splitlines():
        name = name.strip()
        if name.endswith(('.txt', '.bmp', '.png')):
            vm.pull(guest + '\\' + name, str(base / ('w53-' + name)))
    if 'RESULT PASS' not in report:
        raise SystemExit('W53 QEMU acceptance failed')
finally:
    guard()
    vm.run('schtasks /delete /tn Voyager7W53Qemu /f')
