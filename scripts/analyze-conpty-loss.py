#!/usr/bin/env python3
"""Attribute every absent number in instrumented run zero to its last removal.
Offsets are half-open byte ranges in the paired trace. No VT is rewritten.
"""
import pathlib,re,ast,sys
root=pathlib.Path(sys.argv[1] if len(sys.argv)>1 else 'build/conpty-experiment/inbox-baseline')
s=(root/'events.txt').read_text();trace=(root/'storm-0-trace.txt').read_bytes()
events=[]
for header,data in zip(s.splitlines()[::2],s.splitlines()[1::2]):
 screen,history=data.removeprefix('screen=').split(' history=');screen=ast.literal_eval(screen);history=ast.literal_eval(history)
 events.append((header,int(re.search(r'offset=(\d+)',header)[1]),screen,history))
final=(root/'storm-0-grid.txt').read_text();found={int(''.join(re.findall(r'\[([^]]*)\]',row)).strip()[1:]) for row in final.splitlines() if row.startswith('row ') and ''.join(re.findall(r'\[([^]]*)\]',row)).strip().startswith('N')}
report=[]
for n in range(1,241):
 key=f'N{n:04}'
 if n in found:continue
 transitions=[]
 for i in range(1,len(events)):
  prev,cur=events[i-1],events[i]
  if key in prev[2]+prev[3] and key not in cur[2]+cur[3]:transitions.append(i)
 if not transitions:report.append(f'{key}: no disappearance captured');continue
 i=transitions[-1];prev,cur=events[i-1],events[i]
 report.append(f'{key}: {prev[0]} -> {cur[0]}\n  before screen={prev[2]} history={prev[3]}\n  after screen={cur[2]} history={cur[3]}\n  bytes[{prev[1]}:{cur[1]}]={trace[prev[1]:cur[1]]!r}')
pathlib.Path('build/conpty-experiment/loss-evidence.txt').write_text('\n'.join(report));print('\n'.join(report[:3]));print('lost',240-len(found))
