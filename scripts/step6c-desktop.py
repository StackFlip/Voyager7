#!/usr/bin/env python3
"""Opt-in native desktop acceptance. Run under flock build/vm.lock in the dev shell."""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path('build/step6c')
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT8M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\step6c\desktop.ps1</Arguments></Exec></Actions></Task>
'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in ['win7', 'win10']:
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\step6c mkdir C:\v7\step6c')
    vm.run(r'del /q C:\v7\step6c\acceptance.txt C:\v7\step6c\done.txt')
    vm.push('scripts/step6c-desktop.ps1', r'C:\v7\step6c\desktop.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\step6c\task.xml')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\step6c\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\step6c\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7Step6C /xml C:\v7\step6c\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7Step6C'), flush=True)
        report = ''
        for attempt in range(300):
            time.sleep(1)
            _, done, _ = vm.run(r'type C:\v7\step6c\done.txt')
            if 'DONE' in done:
                break
        _, report, _ = vm.run(r'type C:\v7\step6c\acceptance.txt')
        print(report, flush=True)
        failed |= 'RESULT PASS' not in report
        for name in ['acceptance.txt', 'screen.png', 'backend.png', 'cell.png', 'keyboard.png', 'io.png']:
            try:
                vm.pull('C:\\v7\\step6c\\' + name, str(base / (domain + '-' + name)))
            except BaseException as error:
                print(error, flush=True)
        if domain == 'win10':
            for name in ['backend-live.png','keyboard-live.png','io-live.png']:
                try: vm.pull('C:\\v7\\step6c\\'+name,str(base/(domain+'-'+name)))
                except BaseException as error: print(error,flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7Step6C /f')
raise SystemExit(int(failed))
