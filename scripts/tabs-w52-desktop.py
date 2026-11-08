#!/usr/bin/env python3
"""W52 look capture on the VirtualBox `win7` VM (Aero via VBoxSVGA 3D).

usage: tabs-w52-desktop.py <local exe> <prefix> [themes 0|1] [full|plus|themes]
Runs scripts/tabs-w52-desktop.ps1 on the interactive desktop through a
scheduled task with an interactive token, then pulls the PNGs into
build/tabs-w52/. Uses VBoxManage only; never the libvirt/QEMU VMs.
"""
import pathlib
import subprocess
import sys
import time

VM = 'win7'
AUTH = ['--username', 'vboxuser', '--password', 'sal']
BASE = 'C:\\v7\\w52'
OUT = pathlib.Path('build/tabs-w52')


def guest(*args, check=True):
    cmd = ['VBoxManage', 'guestcontrol', VM, *AUTH, *args]
    result = subprocess.run(cmd, capture_output=True, text=True)
    if check and result.returncode != 0:
        raise SystemExit(f'{" ".join(args[:3])}: {result.stderr.strip()}')
    return result.stdout


def cmd(line, check=False):
    return guest('run', '--exe', 'C:\\Windows\\System32\\cmd.exe', '--', 'cmd', '/c', line, check=check)


def push(local, remote):
    guest('copyto', str(pathlib.Path(local).resolve()), remote)


def main():
    exe, prefix = sys.argv[1], sys.argv[2]
    themes = sys.argv[3] if len(sys.argv) > 3 else '1'
    mode = sys.argv[4] if len(sys.argv) > 4 else 'full'
    OUT.mkdir(parents=True, exist_ok=True)
    cmd(f'if not exist {BASE} mkdir {BASE}')
    cmd(f'del /q {BASE}\\{prefix}-*.png {BASE}\\{prefix}-report.txt {BASE}\\done.txt')
    name = f'{prefix}.exe'
    if exe.startswith('guest:'):
        # Copy an executable already on the guest (e.g. the W51 desktop build).
        cmd(f'copy /y "{exe[6:]}" {BASE}\\{name}', check=True)
    else:
        push(exe, f'{BASE}\\{name}')
    push('scripts/tabs-w52-desktop.ps1', f'{BASE}\\desktop.ps1')
    task = (
        '<?xml version="1.0" encoding="UTF-16"?>\n'
        '<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">'
        '<Principals><Principal id="Author"><UserId>vboxuser</UserId><LogonType>InteractiveToken</LogonType>'
        '<RunLevel>LeastPrivilege</RunLevel></Principal></Principals>'
        '<Settings><ExecutionTimeLimit>PT10M</ExecutionTimeLimit></Settings>'
        '<Actions Context="Author"><Exec><Command>cmd.exe</Command>'
        f'<Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File {BASE}\\desktop.ps1 '
        f'{name} {prefix} {themes} {mode} &gt; {BASE}\\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; {BASE}\\done.txt</Arguments>'
        '</Exec></Actions></Task>\n'
    )
    xml = OUT / 'task.xml'
    xml.write_text(task, encoding='utf-16')
    push(str(xml), f'{BASE}\\task.xml')
    try:
        print(cmd(f'schtasks /create /tn Voyager7W52 /xml {BASE}\\task.xml /f'))
        print(cmd('schtasks /run /tn Voyager7W52'))
        for _ in range(900):
            time.sleep(1)
            if 'DONE' in cmd(f'if exist {BASE}\\done.txt echo DONE'):
                break
        print(cmd(f'type {BASE}\\{prefix}-report.txt'))
        print(cmd(f'type {BASE}\\stdout.txt'))
        listing = cmd(f'dir /b {BASE}\\{prefix}-*.png')
        for png in listing.split():
            guest('copyfrom', f'{BASE}\\{png}', str(OUT / png))
            print('pulled', OUT / png)
    finally:
        cmd('schtasks /delete /tn Voyager7W52 /f')


if __name__ == '__main__':
    main()
