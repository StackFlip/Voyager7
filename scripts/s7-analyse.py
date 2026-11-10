#!/usr/bin/env python3
"""Summarize raw evidence without third-party dependencies."""
import csv,pathlib,sys,statistics,collections,json
p=pathlib.Path(sys.argv[1]);rows=list(csv.reader((p/'events.csv').open()));freq=int(rows[0][2]);events=[r for r in rows if r[0]=='E']
print('frequency',freq,'events',len(events))
print('SETUP', [r for r in rows if r[0] in ('CONSOLE','HOOK','DONE')])
for stage in sorted(set(int(r[1]) for r in events)):
 for hook in range(3):
  es=[r for r in events if int(r[1])==stage and int(r[2])==hook]
  if es: print('EVENTS',stage,hook,dict(collections.Counter(hex(int(r[5])) for r in es)),'first_ms',round(min(int(r[4]) for r in es)*1000/freq,3),'last_ms',round(max(int(r[4]) for r in es)*1000/freq,3),'samples',[r[5:11] for r in es[:3]])
reads=[r for r in rows if r[0]=='READ']
for key,rs in __import__('itertools').groupby(sorted(reads,key=lambda r:(r[2],r[3],r[4],r[5],r[6])),lambda r:(r[2],r[3],r[4],r[5],r[6])):
 rs=list(rs);times=[int(r[7])*1000/freq for r in rs];print('READ',key,'n',len(rs),'median_ms',round(statistics.median(times),3),'max_ms',round(max(times),3),'rects',sorted(set(tuple(r[8:10]) for r in rs)))
benches=[r for r in rows if r[0]=='BENCH']
for visible in ['false','true']:
 for scope in ['0','1','2']:
  off=[int(r[5])*1000/freq for r in benches if r[1:4]==[visible,'false',scope]];on=[int(r[5])*1000/freq for r in benches if r[1:4]==[visible,'true',scope]]
  if off and on: print('BENCH',visible,scope,'off',list(map(lambda x:round(x,2),off)),'on',list(map(lambda x:round(x,2),on)),'medians',round(statistics.median(off),2),round(statistics.median(on),2),'ratio',round(statistics.median(on)/statistics.median(off),3))
if (p/'helper.csv').exists():
 print('HELPER',(p/'helper.csv').read_text())
 hr=list(csv.reader((p/'helper.csv').open()));causes=[r for r in hr if r[0]=='CAUSE']
 for i,c in enumerate(causes):
  begin=int(c[2]);end=int(causes[i+1][2]) if i+1<len(causes) else begin+freq
  es=[r for r in events if int(r[2])==0 and begin<=int(r[3])<end]
  print('HELPER_EVENTS',c[1],dict(collections.Counter(hex(int(r[5])) for r in es)),'latency_ms',round((int(es[0][3])-begin)*1000/freq,3) if es else None,'scroll',sum(int(r[8]) for r in es if int(r[5])==0x4004),'samples',[r[5:11] for r in es[:4]])
for scope in ['0','1','2']:
 rs=[r for r in rows if r[0]=='TARGET' and r[2]==scope]
 off=[int(r[4])*1000/freq for r in rs if r[1]=='false'];on=[int(r[4])*1000/freq for r in rs if r[1]=='true']
 if off and on:print('TARGET',scope,'off',off,'on',on,'median_off',statistics.median(off),'median_on',statistics.median(on),'ratio',statistics.median(on)/statistics.median(off))
