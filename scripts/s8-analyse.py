#!/usr/bin/env python3
"""Summarize QPC measurements. Percentiles: nearest rank; paired bootstrap CI."""
import csv,sys,pathlib,statistics,random,math,json,collections
root=pathlib.Path(sys.argv[1]);groups=collections.defaultdict(list);paired=collections.defaultdict(dict)
def add(label,mode,rep,value):groups[label,mode].append(value);paired[label,rep][mode]=value
for file in root.glob('*.csv'):
 for r in csv.reader(file.open(errors='replace')):
  if not r:continue
  if r[0]=='MICRO' and len(r)>=8:add(('WriteConsoleW' if r[1]=='true' else 'WriteFile')+' '+r[2]+' units (ns/call)',r[6],r[7],int(r[4])/int(r[5])*1e9/int(r[3]))
  if r[0]=='TRANSPORT' and r[3]!='off':add('transport notice (ns/call)',r[3],r[4],int(r[1])/int(r[2])*1e9/10000)
  if r[0]=='RUN' and r[2] in ('cmd','powershell','--empty','wow'):
   add(r[2]+' injection (ms)',r[3],r[1],int(r[6])/1e4)
   add(r[2]+' total (ms)',r[3],r[1],int(r[7])/1e4)
  if r[0]=='THROUGHPUT':add(r[2]+' elapsed (s)',r[3],r[1],int(r[7])/1e7)
  if r[0]=='RELIABILITY':add('reliability injection (ms)','ring',r[1],int(r[4])/1e4)
lines=['| Metric | Mode | Median | p95 | n |','|---|---|---:|---:|---:|']
for (label,mode),v in sorted(groups.items()):lines.append(f'| {label} | {mode} | {statistics.median(v):.3f} | {sorted(v)[math.ceil(.95*len(v))-1]:.3f} | {len(v)} |')
lines+=['','Paired changes versus off; 95% percentile bootstrap CI of the median (10,000 resamples, seed 8).','| Metric | Mode | Median difference | p95 difference | 95% CI | n pairs |','|---|---|---:|---:|---:|---:|']
rng=random.Random(8)
for label in sorted({a for a,b in groups}):
 for mode in ('ring','pipe','event'):
  diffs=[v[mode]-v['off'] for (l,rep),v in paired.items() if l==label and mode in v and 'off' in v]
  if not diffs:continue
  bs=sorted(statistics.median(rng.choices(diffs,k=len(diffs))) for _ in range(10000))
  ci=f'[{bs[249]:+.3f}, {bs[9749]:+.3f}]' if len(diffs)>=5 else 'insufficient pairs'
  lines.append(f'| {label} | {mode} | {statistics.median(diffs):+.3f} | {sorted(diffs)[math.ceil(.95*len(diffs))-1]:+.3f} | {ci} | {len(diffs)} |')
(root/'summary.md').write_text('\n'.join(lines)+'\n');(root/'summary.json').write_text(json.dumps({a+' / '+b:v for (a,b),v in groups.items()},indent=2));print('\n'.join(lines))
