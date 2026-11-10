#!/usr/bin/env python3
"""Stop only S8 executables and their descendants; leave guests running/signed in."""
import csv,fcntl,io,pathlib,sys
sys.path.insert(0,'scripts');import win7vm as vm
vm.DOM=sys.argv[1];out=pathlib.Path('build/s8')/(vm.DOM+'-cleanup.txt');log=[]
def call(fn,*a):
 with open('build/vm.lock','w') as lock:
  fcntl.flock(lock,fcntl.LOCK_EX);return fn(*a)
def run(cmd):
 r=call(vm.run,cmd);log.append((cmd,r));return r
session=run('query user')
if 'Active' not in session[1]:raise SystemExit('No active session; stopping VM work')
cmd='wmic process get ExecutablePath,ParentProcessId,ProcessId /format:csv'
rows=list(csv.DictReader(io.StringIO(call(vm.run,cmd)[1].strip().replace('\r',''))))
for row in rows:
 if row.get('ExecutablePath','').lower().startswith('c:\\v7\\s8\\'):
  pid=row['ProcessId'].strip()
  if pid.isdigit():run('taskkill /pid '+pid+' /t /f')
for name in ['Voyager7S8','Voyager7S8Extend']:
 run('schtasks /end /tn '+name)
 run('schtasks /delete /tn '+name+' /f')
rows=list(csv.DictReader(io.StringIO(call(vm.run,cmd)[1].strip().replace('\r',''))))
remaining=[r for r in rows if r.get('ExecutablePath','').lower().startswith('c:\\v7\\s8\\')]
log.append(('remaining S8 processes',remaining));run('query user')
out.write_text('\n'.join(repr(x) for x in log)+'\n');print(out, 'remaining',remaining)
if remaining:raise SystemExit('S8 process cleanup incomplete')
