#!/usr/bin/env python3
"""Under vm.lock, verify cleanup of the cmd PID recorded in this run's log."""
import sys,csv,json,pathlib
sys.path.insert(0,'scripts');import win7vm as vm
p=pathlib.Path(sys.argv[1]);rows=list(csv.reader((p/'events.csv').open()))
# Avoid pid reuse: only terminate a surviving matching cmd.exe with probe as parent.
cmd=next(r[2] for r in rows if r[0]=='CONSOLE');probe=rows[0][4]
query='wmic process where ProcessId='+cmd+' get Name,ProcessId,ParentProcessId'
print(vm.run(query))
print(vm.run(r'schtasks /query /tn Voyager7S7'))
# Get source images as independent corroboration of QueryFullProcessImageName.
sources=[r[1] for r in rows if r[0]=='SOURCE']
for pid in sources:print(vm.run('wmic process where ProcessId='+pid+' get Name,ProcessId,ParentProcessId'))
print(vm.run("wmic process where Name='probe.exe' get ProcessId,ExecutablePath"))
