#!/usr/bin/env python3
"""W72: run a PowerShell probe on the VirtualBox `win7` VM's interactive desktop (Aero)
and pull its outputs. VirtualBox only: never start or touch the libvirt/QEMU VMs
while this runs (both hypervisors at once freeze the QEMU guests).

  scripts/w72-run.py SCRIPT.ps1 OUTDIR [EXE ...] [-- extra ps args]

The script runs as the interactive scheduled task Voyager7W72 from C:\\v7\\w72 and
writes C:\\v7\\w72\\acceptance.txt; every line `SHOT name ...` is pulled as
name.png into OUTDIR. Each EXE is pushed into C:\\v7\\w72 under its own base name.
Pass -elevate to the probe for an elevated run (the administrator shield): it
relaunches itself through UAC and this driver answers the prompt.
"""
import os
import pathlib
import subprocess
import sys
import time

VM = 'win7'
AUTH = ['--username', 'vboxuser', '--password', 'sal']
BASE = 'C:\\v7\\w72'
TASK = 'Voyager7W72'


def guest(*args, check=True):
    result = subprocess.run(['VBoxManage', 'guestcontrol', VM, *AUTH, *args],
                            capture_output=True, text=True, errors='replace')
    if check and result.returncode != 0:
        raise SystemExit(f'{" ".join(args[:3])}: {result.stderr.strip()}')
    return result.stdout


def cmd(line, check=False):
    return guest('run', '--exe', 'C:\\Windows\\System32\\cmd.exe', '--', 'cmd', '/c', line,
                 check=check)


def push(local, remote):
    guest('copyto', str(pathlib.Path(local).resolve()), remote)


def pull(remote, local):
    guest('copyfrom', remote, str(pathlib.Path(local).resolve()), check=False)


def main():
    argv = sys.argv[1:]
    extra = ''
    if '--' in argv:
        extra = ' '.join(argv[argv.index('--') + 1:])
        argv = argv[:argv.index('--')]
    script, out = argv[0], pathlib.Path(argv[1])
    exes = argv[2:]
    out.mkdir(parents=True, exist_ok=True)
    level = os.environ.get('W72_RUNLEVEL', 'LeastPrivilege')
    escaped = extra.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;')
    xml = (
        '<?xml version="1.0" encoding="UTF-16"?>\n'
        '<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">'
        '<Principals><Principal id="Author"><UserId>vboxuser</UserId>'
        f'<LogonType>InteractiveToken</LogonType><RunLevel>{level}</RunLevel></Principal></Principals>'
        '<Settings><ExecutionTimeLimit>PT20M</ExecutionTimeLimit></Settings>'
        '<Actions Context="Author"><Exec><Command>cmd.exe</Command>'
        f'<Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File {BASE}\\probe.ps1 '
        f'{escaped} &gt; {BASE}\\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; {BASE}\\done.txt</Arguments>'
        '</Exec></Actions></Task>\n')
    (out / 'task.xml').write_text(xml, encoding='utf-16')
    cleanup = ("Get-Process | Where-Object { $_.Path -like 'C:\\v7\\w72\\*' } | Stop-Process -Force\n"
               "Get-Process notepad -ErrorAction SilentlyContinue | Where-Object "
               "{ $_.MainWindowTitle -like 'w72*' } | Stop-Process -Force\n")
    (out / 'cleanup.ps1').write_text(cleanup)
    cmd(f'if not exist {BASE} mkdir {BASE}')
    cmd(f'del /q {BASE}\\acceptance.txt {BASE}\\done.txt {BASE}\\*.png {BASE}\\stdout.txt')
    push(script, f'{BASE}\\probe.ps1')
    push(out / 'task.xml', f'{BASE}\\task.xml')
    push(out / 'cleanup.ps1', f'{BASE}\\cleanup.ps1')
    for exe in exes:
        push(exe, f'{BASE}\\{pathlib.Path(exe).name}')
    failed = True
    try:
        cmd(f'schtasks /create /tn {TASK} /xml {BASE}\\task.xml /f', check=True)
        cmd(f'schtasks /run /tn {TASK}', check=True)
        for _ in range(1200):
            time.sleep(1)
            state = cmd(f'if exist {BASE}\\done.txt (echo DONE) else if exist {BASE}\\consent.txt echo CONSENT')
            if 'DONE' in state:
                break
            if 'CONSENT' in state:
                # The UAC prompt for the probe's elevated copy: Alt+Y on the
                # secure desktop, from the host keyboard.
                time.sleep(4)
                subprocess.run(['VBoxManage', 'controlvm', VM, 'keyboardputscancode',
                                '38', '15', '95', 'b8'], check=False)
                cmd(f'del /q {BASE}\\consent.txt')
        report = cmd(f'type {BASE}\\acceptance.txt')
        stdout = cmd(f'type {BASE}\\stdout.txt')
        print(report, flush=True)
        if stdout.strip():
            print('STDOUT:', stdout, flush=True)
        failed = 'RESULT PASS' not in report
        (out / 'acceptance.txt').write_text(report)
        for line in report.splitlines():
            if line.startswith('SHOT '):
                name = line.split()[1]
                pull(f'{BASE}\\{name}.png', out / f'{name}.png')
    finally:
        cmd(f'schtasks /delete /tn {TASK} /f')
        # PowerShell under guestcontrol waits on its stdin: feed it NUL.
        cmd(f'powershell -NoProfile -ExecutionPolicy Bypass -File {BASE}\\cleanup.ps1 < NUL')
    raise SystemExit(int(failed))


if __name__ == '__main__':
    main()
