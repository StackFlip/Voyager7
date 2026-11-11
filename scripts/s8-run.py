#!/usr/bin/env python3
"""Interactive S8 task; lock each guest operation, never the whole experiment."""
import pathlib,sys,time,fcntl,os
assert os.environ.get("WIN7VM_DOMAIN") == "win7", "Set WIN7VM_DOMAIN=win7"
sys.path.insert(0,'scripts');import win7vm as vm
domain=sys.argv[1];mode=sys.argv[2] if len(sys.argv)>2 else 'quick'; vm.DOM=domain
out=pathlib.Path('build/s8')/(domain+'-'+mode);out.mkdir(parents=True,exist_ok=True)
def locked(fn,*args):
 with open('build/vm.lock','w') as lock:
  fcntl.flock(lock,fcntl.LOCK_EX);return fn(*args)
def run(s):
 r=locked(vm.run,s);print(s,r,flush=True);return r
session=run('query user')
if 'Active' not in session[1]:raise SystemExit('No active session; stopping VM work')
run(r'if not exist C:\v7\s8 mkdir C:\v7\s8')
xml=r'''<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT40M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c C:\v7\s8\s8probe.exe MODE &amp; echo DONE &gt; C:\v7\s8\done.txt</Arguments></Exec></Actions></Task>'''.replace('MODE',mode)
(out/'task.xml').write_text(xml,encoding='utf-16')
run(r'del /q C:\v7\s8\done.txt C:\v7\s8\helper-*.csv')
for path,name in [('spikes/win7-console-hook/target/x86_64-pc-windows-gnu/release/s8probe.exe','s8probe.exe'),('spikes/win7-console-hook/target/x86_64-pc-windows-gnu/release/s8hook.dll','s8hook.dll'),(str(out/'task.xml'),'task.xml')]:locked(vm.push,path,'C:\\v7\\s8\\'+name)
run(r'schtasks /create /tn Voyager7S8 /xml C:\v7\s8\task.xml /f');run(r'schtasks /run /tn Voyager7S8')
for attempt in range(2400):
 time.sleep(1)
 if attempt%10:continue
 if 'DONE' in locked(vm.run,r'if exist C:\v7\s8\done.txt echo DONE')[1]:break
 if attempt%60==0:
  if 'Active' not in locked(vm.run,'query user')[1]:raise SystemExit('Guest is not active; stop VM work')
  snap=locked(vm.run,r'type C:\v7\s8\results.csv')[1]
  (out/'live.csv').write_text(snap)
  print('progress',attempt,snap.splitlines()[-1] if snap else 'no rows',flush=True)
else:raise SystemExit('Task timeout: inspect only S8 processes before cleanup')
locked(vm.pull,r'C:\v7\s8\results.csv',str(out/'results.csv'))
for name in ['s8probe.exe','s8hook.dll']:locked(vm.pull,'C:\\v7\\s8\\'+name,str(out/name))
# Concatenate helper logs without requiring guest archiving tools.
run(r'copy /b C:\v7\s8\helper-*.csv C:\v7\s8\helpers.csv >nul')

if 'throughput' not in mode:locked(vm.pull,r'C:\v7\s8\helpers.csv',str(out/'helpers.csv'))
run(r'schtasks /delete /tn Voyager7S8 /f')
run(r'wmic process get ProcessId,ExecutablePath > C:\v7\s8\processes.txt')
locked(vm.pull,r'C:\v7\s8\processes.txt',str(out/'processes.txt'))
