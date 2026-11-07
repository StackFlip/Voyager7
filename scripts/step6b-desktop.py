#!/usr/bin/env python3
"""Opt-in native desktop acceptance. Run under flock build/vm.lock in the dev shell."""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path('build/step6b')
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT3M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\step6b\desktop.ps1</Arguments></Exec></Actions></Task>
'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in ['win7', 'win10']:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\step6b mkdir C:\v7\step6b')
    vm.run(r'del /q C:\v7\step6b\acceptance.txt')
    vm.push('scripts/step6b-desktop.ps1', r'C:\v7\step6b\desktop.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\step6b\task.xml')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\step6b\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\step6b\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7Step6B /xml C:\v7\step6b\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7Step6B'), flush=True)
        report = ''
        for attempt in range(120):
            time.sleep(1)
            _, report, _ = vm.run(r'type C:\v7\step6b\acceptance.txt')
            if 'RESULT ' in report:
                break
        print(report, flush=True)
        failed |= 'RESULT PASS' not in report
        for name in ['acceptance.txt', 'settings-color.png', 'settings-error.png']:
            try:
                vm.pull('C:\\v7\\step6b\\' + name, str(base / (domain + '-' + name)))
            except BaseException as error:
                print(error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7Step6B /f')
raise SystemExit(int(failed))
