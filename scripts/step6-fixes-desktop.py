#!/usr/bin/env python3
r"""Real-desktop screenshots of the Step 6 native tools on both VM guests.

Run in the dev shell after building the release binary and sidecars:
  nix develop -c flock build/vm.lock python3 scripts/step6-fixes-desktop.py
Uses only C:\v7\fixes, removes its scheduled task and closes its processes.
"""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path(__import__('os').environ.get('VOYAGER7_INSPECTOR_OUTPUT', 'build/step6-fixes'))
base.mkdir(parents=True, exist_ok=True)
xml = r"""<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT8M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\fixes\shots.ps1</Arguments></Exec></Actions></Task>
"""
inspector_only = __import__('os').environ.get('VOYAGER7_INSPECTOR_ONLY') == '1'
if inspector_only:
    xml = xml.replace('</Arguments>', ' -InspectorOnly</Arguments>')
(base / 'task.xml').write_text(xml, encoding='utf-16')
names = ['notice', 'paste-confirmation', 'settings-maximized', 'themed-buttons', 'settings-color', 'settings-palette', 'settings-keybind', 'settings-error',
         'inspector-hover-terminal', 'inspector-hover-left', 'inspector-nav', 'inspector-screen-keyboard', 'inspector-screen-active-page', 'inspector-screen', 'inspector-modes', 'inspector-surface', 'inspector-cell', 'inspector-keyboard', 'inspector-io',
         'inspector-backend', 'inspector-keyboard-live', 'inspector-io-live',
         'inspector-backend-live']
if inspector_only:
    names = [name for name in names if name.startswith('inspector-')]
domains = [d for d in __import__('sys').argv[1:]] or ['win7', 'win10']
failures = []
for domain in domains:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\fixes mkdir C:\v7\fixes')
    vm.run(r'del /q C:\v7\fixes\*.png C:\v7\fixes\report.txt C:\v7\fixes\done.txt')
    vm.push('scripts/step6-fixes-desktop.ps1', r'C:\v7\fixes\shots.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\fixes\task.xml')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\fixes\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\fixes\\' + name)
    try:
        vm.run(r'schtasks /create /tn Voyager7Fixes /xml C:\v7\fixes\task.xml /f')
        vm.run(r'schtasks /run /tn Voyager7Fixes')
        for attempt in range(400):
            time.sleep(1)
            _, done, _ = vm.run(r'type C:\v7\fixes\done.txt')
            if 'DONE' in done:
                break
        _, report, _ = vm.run(r'type C:\v7\fixes\report.txt')
        print(report, flush=True)
        (base / (domain + '-report.txt')).write_text(report)
        if 'RESULT DONE' not in report:
            failures.append(domain)
        for name in names:
            if domain == 'win7' and (name.endswith('-live') or name == 'paste-confirmation'):
                continue
            try:
                vm.pull('C:\\v7\\fixes\\' + name + '.png', str(base / (domain + '-' + name + '.png')))
            except BaseException as error:
                print(name, error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7Fixes /f')

if failures:
    raise SystemExit("Desktop acceptance failed: " + ", ".join(failures))
