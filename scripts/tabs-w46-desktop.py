#!/usr/bin/env python3
"""Opt-in native desktop acceptance. Run under flock build/vm.lock in the dev shell."""
import importlib.util
import pathlib
import time
spec = importlib.util.spec_from_file_location('vm', 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
strip_probe = '--strip' in __import__('sys').argv
if strip_probe: __import__('sys').argv.remove('--strip')
variant = 'tabs-w49' if strip_probe else 'tabs-w46'
base = pathlib.Path('build/' + variant)
base.mkdir(parents=True, exist_ok=True)
xml = r'''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\tabs-w46\desktop.ps1</Arguments></Exec></Actions></Task>
'''
xml = xml.replace('tabs-w46', variant)
if strip_probe:
    xml = xml.replace(r'<Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\tabs-w49\desktop.ps1</Arguments>', r'<Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\tabs-w49\desktop.ps1 &gt; C:\v7\tabs-w49\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\tabs-w49\done.txt</Arguments>')
(base / 'task.xml').write_text(xml, encoding='utf-16')
failed = False
for domain in (__import__('sys').argv[1:] or ['win7', 'win10']):
    vm.DOM = domain
    original_run, original_push, original_pull = vm.run, vm.push, vm.pull
    vm.run = lambda text: original_run(text.replace('tabs-w46', variant))
    vm.push = lambda source, target: original_push(source.replace('tabs-w46', variant), target.replace('tabs-w46', variant))
    vm.pull = lambda source, target: original_pull(source.replace('tabs-w46', variant), target)
    print(domain, flush=True)
    vm.run(r'if not exist C:\v7\tabs-w46 mkdir C:\v7\tabs-w46')
    vm.run(r'del /q C:\v7\tabs-w46\acceptance.txt C:\v7\tabs-w46\done.txt C:\v7\tabs-w46\stdout.txt')
    vm.push('scripts/tabs-w46-desktop.ps1', r'C:\v7\tabs-w46\desktop.ps1')
    vm.push(str(base / 'task.xml'), r'C:\v7\tabs-w46\task.xml')
    vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe', r'C:\v7\tabs-w46\voyager7.exe')
    for name in ['conpty.dll', 'OpenConsole.exe']:
        vm.push('build/sidecar/conpty/' + name, 'C:\\v7\\tabs-w46\\' + name)
    try:
        print(vm.run(r'schtasks /create /tn Voyager7TabsW46 /xml C:\v7\tabs-w46\task.xml /f'), flush=True)
        print(vm.run(r'schtasks /run /tn Voyager7TabsW46'), flush=True)
        report = ''
        for attempt in range(240):
            time.sleep(1)
            _, report, _ = vm.run(r'type C:\v7\tabs-w46\acceptance.txt')
            if 'RESULT ' in report:
                break
            if strip_probe:
                _, done, _ = vm.run(r'if exist C:\v7\tabs-w46\done.txt echo DONE')
                if 'DONE' in done:
                    _, report, _ = vm.run(r'type C:\v7\tabs-w46\acceptance.txt')
                    print(vm.run(r'type C:\v7\tabs-w46\stdout.txt'), flush=True)
                    break
        print(report, flush=True)
        failed |= 'RESULT PASS' not in report
        for name in (['acceptance.txt', '1-tab.png', '2-tabs.png', 'after-plus.png', '5-tabs.png', '20-tabs.png', 'hover.png', 'close-hover.png', 'tooltip.png', 'drag.png', 'menu.png', 'light.png'] if strip_probe else ['acceptance.txt', '1-tab.png', '5-tabs.png', 'diag.vt.txt']):
            try:
                vm.pull('C:\\v7\\tabs-w46\\' + name, str(base / (domain + '-' + name)))
            except BaseException as error:
                print(error, flush=True)
    finally:
        vm.run(r'schtasks /delete /tn Voyager7TabsW46 /f')
        vm.run, vm.push, vm.pull = original_run, original_push, original_pull
raise SystemExit(int(failed))
