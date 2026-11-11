#!/usr/bin/env python3
"""S8 November 11: median/p95 and reproducible percentile bootstrap median CIs."""
import csv, pathlib, statistics as st, random, math, json, sys, collections
root=pathlib.Path(sys.argv[1]); groups=collections.defaultdict(dict)
for fn in ['results.csv','helpers.csv']:
 p=root/fn
 if not p.exists(): continue
 for r in csv.reader(p.open(errors='replace')):
  if not r: continue
  if r[0]=='THROUGHPUT':
   assert r[4:6]==['0','0'],r
   for i,label in [(7,'elapsed s'),(8,'process CPU s'),(9,'conhost CPU s')]: groups[r[2]+' '+label,r[3]][int(r[1])]=int(r[i])/1e7
  elif r[0]=='MICRO':groups[('WriteConsoleW' if r[1]=='true' else 'WriteFile')+' '+r[2]+' ns/call',r[6]][int(r[7])]=int(r[4])/int(r[5])*1e9/int(r[3])
  elif r[0]=='TRANSPORT' and r[3]!='off':groups['notice ns/call',r[3]][int(r[4])]=int(r[1])/int(r[2])*1e9/10000
rng=random.Random(811)
def ci(v):
 b=sorted(st.median(rng.choices(v,k=len(v))) for _ in range(10000));return f'[{b[249]:.3f}, {b[9749]:.3f}]'
def p95(v):return sorted(v)[math.ceil(.95*len(v))-1]
lines=['| Metric | Mode | Median | p95 | n | 95% CI median |','|---|---|---:|---:|---:|---|']
for (label,mode),d in sorted(groups.items()):
 v=list(d.values());lines.append(f'| {label} | {mode} | {st.median(v):.3f} | {p95(v):.3f} | {len(v)} | {ci(v)} |')
lines+=['','Paired changes versus off (absolute units above; elapsed also reports paired percent).','| Metric | Mode | Median change | p95 change | n | 95% CI median change |','|---|---|---:|---:|---:|---|']
for label in sorted({l for l,m in groups}):
 for mode in ['ring','pipe']:
  base=groups.get((label,'off'),{}); d=groups.get((label,mode),{}); reps=sorted(base.keys()&d.keys())
  if not reps:continue
  v=[d[r]-base[r] for r in reps];lines.append(f'| {label} | {mode} | {st.median(v):+.3f} | {p95(v):+.3f} | {len(v)} | {ci(v)} |')
  if label.endswith('elapsed s'):
   v=[100*(d[r]/base[r]-1) for r in reps];lines.append(f'| {label} (%) | {mode} | {st.median(v):+.3f} | {p95(v):+.3f} | {len(v)} | {ci(v)} |')
lines+=['','Direct paired pipe minus ring (positive means pipe costs more).', '| Metric | Median change | p95 change | n | 95% CI median change |', '|---|---:|---:|---:|---|']
for label in sorted({l for l,m in groups}):
 base=groups.get((label,'ring'),{}); d=groups.get((label,'pipe'),{}); reps=sorted(base.keys()&d.keys())
 if not reps:continue
 v=[d[r]-base[r] for r in reps];lines.append(f'| {label} | {st.median(v):+.3f} | {p95(v):+.3f} | {len(v)} | {ci(v)} |')
(root/'settle-summary.md').write_text('\n'.join(lines)+'\n');(root/'settle-summary.json').write_text(json.dumps({f'{l} / {m}':d for (l,m),d in groups.items()},indent=2))
print('\n'.join(lines))
