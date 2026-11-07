#!/usr/bin/env python3
"""Run under `flock build/vm.lock python3 scripts/run-conpty-experiment.py`.
Build voyager7 with --features conpty-experiment and fetch the dependency first.
This directly uses win7vm.py; never wrap cargo xtask vm-* in an outer lock.
"""
import sys,pathlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent));import win7vm as vm
vm.DOM='win10'
root=pathlib.Path('build/conpty-experiment')
vm.run(r'mkdir C:\v7\conpty 2>nul')
vm.push('target/x86_64-pc-windows-gnu/release/voyager7.exe',r'C:\v7\experiment.exe')
for f in ['conpty.dll','OpenConsole.exe']:vm.push(str(root/f),'C:\\v7\\conpty\\'+f)
for name,policy,extra in [('inbox-baseline','baseline',' --extra-probes'),('inbox-reverse','reverse',''),('inbox-drain','drain',''),('inbox-defer','defer',''),('inbox-no-reflow','no-reflow',''),('new-baseline','baseline',' --extra-probes'),('new-quirk','baseline',' --quirk')]:
 d=root/name;d.mkdir(exist_ok=True)
 lib=r' --conpty-library C:\v7\conpty\conpty.dll' if name.startswith('new') else ''
 rc,out,err=vm.run(r'C:\v7\experiment.exe --conpty-smoke --tui-stress --tui-experiment --policy '+policy+lib+extra,600)
 (d/'execution.txt').write_text(str((rc,out,err)));print(name,rc,flush=True)
 for f in ['results','events']+[f'storm-{n}-{part}' for n in range(10) for part in ['trace','grid']]+(['protocols','trace','grid','bug2','flags-0','flags-2','flags-4','flags-6'] if 'extra' in extra else []):
  try:vm.pull('C:\\v7\\tui-'+f+'.txt',str(d/(f+'.txt')))
  except Exception as e:print(e,flush=True)
 print((d/'results.txt').read_text(),flush=True)
