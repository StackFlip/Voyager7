#!/usr/bin/env python3
"""Opt-in native desktop acceptance. Run under flock build/vm.lock in the dev shell."""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
base = pathlib.Path(__import__('os').environ.get('W55_OUT', 'build/menu-w55'))
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\menu-w55\desktop.ps1 &gt; C:\v7\menu-w55\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\menu-w55\done.txt</Arguments></Exec></Actions></Task>
'''
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in (__import__('sys').argv[1:] or ['win7', 'win10']):
    vm.DOM = domain
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\menu-w55 mkdir C:\v7\menu-w55')
    vm.run(r'del /q C:\v7\menu-w55\acceptance.txt C:\v7\menu-w55\done.txt')
    vm.push('scripts/menu-w55-desktop.ps1', r'C:\v7\menu-w55\desktop.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\menu-w55\task.xml')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\menu-w55\voyager7.exe')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7-console.exe', r'C:\v7\menu-w55\voyager7.com')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\menu-w55\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7MenuW55 /xml C:\v7\menu-w55\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7MenuW55'), flush=True)
        report = ''
        for attempt in range(240):
            time.sleep(1)
            _, report, _ = vm.run(r'type C:\v7\menu-w55\acceptance.txt')
            if attempt % 10 == 0: print(report[-2000:], flush=True)
            _, done, _ = vm.run(r'if exist C:\v7\menu-w55\done.txt echo DONE')
            if 'RESULT ' in report or 'DONE' in done:
                _, report, _ = vm.run(r'type C:\v7\menu-w55\acceptance.txt')
                print(vm.run(r'type C:\v7\menu-w55\stdout.txt'), flush=True)
                break
        print(report, flush=True)
        failed |= 'RESULT PASS' not in report
        # RESULT is written before PowerShell's finally block restores the theme.
        # Wait for cmd to close redirected stdout before pulling it through QGA.
        for _ in range(30):
            _, done, _ = vm.run(r'if exist C:\v7\menu-w55\done.txt echo DONE')
            if 'DONE' in done:
                break
            time.sleep(1)
        names = ['acceptance.txt', 'menu.png', 'menu-keyboard.png', 'palette.png', 'about.png', 'stdout.txt']
        if domain == 'win7': names += ['menu-basic.png', 'menu-classic.png']
        else: names += ['menu-inactive.png']
        for name in names:
            try:
                vm.pull('C:\\v7\\menu-w55\\' + name, str(base / (domain + '-' + name)))
            except BaseException as error:
                print(error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7MenuW55 /f')
raise SystemExit(int(failed))
