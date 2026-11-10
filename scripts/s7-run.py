#!/usr/bin/env python3
"""Run under flock build/vm.lock, with WIN7VM_DOMAIN=win7|win10.
InteractiveToken only; never drives the owner's windows or input focus.
Usage: python3 scripts/s7-run.py win7 build/s7/win7
"""
import importlib.util, pathlib, sys, time, os
spec=importlib.util.spec_from_file_location('vm','scripts/win7vm.py')
vm=importlib.util.module_from_spec(spec);spec.loader.exec_module(vm)
domain,out=sys.argv[1],pathlib.Path(sys.argv[2]);out.mkdir(parents=True,exist_ok=True)
mode=sys.argv[3] if len(sys.argv)>3 else ''
assert os.environ.get('WIN7VM_DOMAIN')==domain
vm.DOM=domain
base='C:\\v7\\s7'
xml=r'''<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT12M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>cmd.exe</Command><Arguments>/d /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\v7\s7\probe.ps1 &gt; C:\v7\s7\stdout.txt 2&gt;&amp;1 &amp; echo DONE &gt; C:\v7\s7\done.txt</Arguments></Exec></Actions></Task>'''
xml=xml.replace('probe.ps1 &gt;', 'probe.ps1 '+mode+' &gt;')
(out/'task.xml').write_text(xml,encoding='utf-16')
# Only this probe's executable; its cmd children normally exit themselves.
(out/'cleanup.cmd').write_text('@wmic process where "ExecutablePath=\'C:\\\\v7\\\\s7\\\\probe.exe\'" call terminate\r\n')
for cmd in [r'query user',r'if not exist C:\v7\s7 mkdir C:\v7\s7']:
 rc,o,e=vm.run(cmd);print(cmd,rc,o,e,flush=True)
 if cmd=='query user' and ('Active' not in o): raise SystemExit('No confirmed active desktop; stopping')
for f in ['done.txt','events.csv','helper.csv','session.txt','stdout.txt']:vm.run(f'del /q {base}\\{f}')
for local,name in [('scripts/s7-probe.ps1','probe.ps1'),('spikes/win7-console-events/target/x86_64-pc-windows-gnu/release/win7-console-events.exe','probe.exe'),(str(out/'task.xml'),'task.xml'),(str(out/'cleanup.cmd'),'cleanup.cmd')]:vm.push(local,base+'\\'+name)
try:
 for cmd in [r'schtasks /create /tn Voyager7S7 /xml C:\v7\s7\task.xml /f',r'schtasks /run /tn Voyager7S7']:
  print(vm.run(cmd),flush=True)
 for attempt in range(660):
  time.sleep(1)
  if attempt % 30 == 0:
   for name in ['events.csv','helper.csv','session.txt']:
    try: vm.pull(base+'\\'+name,str(out/name))
    except BaseException: pass
   print('progress',attempt,flush=True)
  if 'DONE' in vm.run(r'if exist C:\v7\s7\done.txt echo DONE')[1]:break
 else:raise RuntimeError('interactive task timeout')
 for name in ['events.csv','helper.csv','session.txt','stdout.txt']:
  try:vm.pull(base+'\\'+name,str(out/name))
  except BaseException as ex:print('pull failed',name,str(ex),flush=True)
 print((out/'session.txt').read_text(),flush=True)
finally:
 print(vm.run(r'schtasks /delete /tn Voyager7S7 /f'),flush=True)
 # End only the exact test shell named in the raw log if it survived a timeout.
 try:
  import csv
  evidence=list(csv.reader((out/'events.csv').open()))
  probe_pid=evidence[0][4]
  for row in evidence:
   if row and row[0]=='CONSOLE':
    rc,listing,err=vm.run('wmic process where ProcessId='+row[2]+' get Name,ParentProcessId,ProcessId')
    if any(line.split()==['cmd.exe',probe_pid,row[2]] for line in listing.splitlines()):
     print(vm.run('taskkill /pid '+row[2]+' /t /f'),flush=True)
    break
 except (OSError,IndexError):pass
 print(vm.run(r'C:\v7\s7\cleanup.cmd'),flush=True)
