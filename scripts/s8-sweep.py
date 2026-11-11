#!/usr/bin/env python3
"""Mark a Win7 timing sweep, stop only S8 on failure, always release marker."""
import os, pathlib, subprocess, sys
marker=pathlib.Path('build/s8/sweep.active')
fd=os.open(marker,os.O_CREAT|os.O_EXCL|os.O_WRONLY)
os.write(fd,f'{os.getpid()} {sys.argv[1]}\n'.encode());os.close(fd)
env={**os.environ,'WIN7VM_DOMAIN':'win7'}
try:
 try:
  subprocess.run([sys.executable,'scripts/s8-run.py','win7',sys.argv[1]],env=env,check=True,timeout=2500)
 except BaseException:
  subprocess.run([sys.executable,'scripts/s8-cleanup.py','win7'],env=env,timeout=90)
  raise
finally:
 marker.unlink(missing_ok=True)
