#!/usr/bin/env python3
r"""Real-desktop screenshots of the Step 6 native tools on both VM guests.

Run in the dev shell after building the release binary and sidecars:
  nix develop -c flock build/vm.lock python3 scripts/step6-design-shots.py
Uses only C:\v7\design, removes its scheduled task and closes its processes.
"""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path('build/step6-design')
base.mkdir(parents=True, exist_ok=True)
xml = r"""<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT8M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\design\shots.ps1</Arguments></Exec></Actions></Task>
"""
(base / 'task.xml').write_text(xml, encoding='utf-16')
names = ['notice', 'settings-color', 'settings-palette', 'settings-keybind', 'settings-error',
         'inspector-screen', 'inspector-cell', 'inspector-keyboard', 'inspector-io',
         'inspector-backend', 'inspector-keyboard-live', 'inspector-io-live',
         'inspector-backend-live']
domains = [d for d in __import__('sys').argv[1:]] or ['win7', 'win10']
for domain in domains:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\design mkdir C:\v7\design')
    vm.run(r'del /q C:\v7\design\*.png C:\v7\design\report.txt C:\v7\design\done.txt')
    vm.push('scripts/step6-design-shots.ps1', r'C:\v7\design\shots.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\design\task.xml')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\design\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\design\\' + name)
    try:
        vm.run(r'schtasks /create /tn Voyager7Design /xml C:\v7\design\task.xml /f')
        vm.run(r'schtasks /run /tn Voyager7Design')
        for attempt in range(400):
            time.sleep(1)
            _, done, _ = vm.run(r'type C:\v7\design\done.txt')
            if 'DONE' in done:
                break
        _, report, _ = vm.run(r'type C:\v7\design\report.txt')
        print(report, flush=True)
        for name in names:
            try:
                vm.pull('C:\\v7\\design\\' + name + '.png', str(base / (domain + '-' + name + '.png')))
            except BaseException as error:
                print(name, error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7Design /f')
