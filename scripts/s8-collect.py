#!/usr/bin/env python3
"""Resume collection of an already launched S8 throughput task, without relaunching."""
import pathlib,sys,time,fcntl
sys.path.insert(0,'scripts');import win7vm as vm
vm.DOM=sys.argv[1];out=pathlib.Path('build/s8')/(vm.DOM+'-throughput')
def call(fn,*a):
 with open('build/vm.lock','w') as lock:
  fcntl.flock(lock,fcntl.LOCK_EX);return fn(*a)
if 'Active' not in call(vm.run,'query user')[1]:raise SystemExit('No active session; stopping VM work')
for attempt in range(720):
 if 'DONE' in call(vm.run,r'if exist C:\v7\s8\done.txt echo DONE')[1]:break
 if attempt%6==0:
  snap=call(vm.run,r'type C:\v7\s8\results.csv')[1]
  pathlib.Path('build/s8/throughput-live.txt').write_text(snap)
  print('progress',attempt*10,snap.splitlines()[-1] if snap else 'no rows',flush=True)
 time.sleep(10)
else:raise SystemExit('Timeout: inspect S8 processes before cleanup')
for name in ['results.csv','s8probe.exe','s8hook.dll']:call(vm.pull,'C:\\v7\\s8\\'+name,str(out/name))
print(call(vm.run,r'schtasks /delete /tn Voyager7S8 /f'),flush=True)
print(call(vm.run,r'wmic process get ProcessId,ExecutablePath > C:\v7\s8\processes.txt'),flush=True)
call(vm.pull,r'C:\v7\s8\processes.txt',str(out/'processes.txt'))
