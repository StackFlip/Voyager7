"""Optional quota race; only uses C:\\v7work\\oom and never touches VM settings."""
import hashlib
import importlib.util
import json
import pathlib
import re
import subprocess
import sys
import time

root = pathlib.Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location('vm', root / 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
artifacts = root / 'build/win7/oom'
results = artifacts / 'results'
results.mkdir(parents=True, exist_ok=True)
binaries = [artifacts / name for name in ('oom-recommit.exe', 'oom-launcher.exe')]
for binary in binaries:
    subprocess.run([sys.executable, str(root / 'scripts/check-win7-imports.py'), str(binary)], check=True)
(results / 'manifest.json').write_text(json.dumps({p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in binaries}, indent=2) + '\n')
vm.qga('guest-ping')
# qga failures propagate immediately: no restart, reconfiguration or retries.
while True:
    rc, out, err = vm.run('tasklist')
    if rc != 0:
        raise SystemExit('tasklist failed: ' + out + err)
    (results / 'tasklist-before.txt').write_text(out + err)
    if not re.search(r'(?im)^\s*(runtime|ghostty-vt-test|ghostty-vt-c-test|oom-launcher|oom-recommit)\.exe\s', out):
        break
    print('VM tests busy; checking again in 60 seconds', flush=True)
    time.sleep(60)
remote = r'C:\v7work\oom'
rc, out, err = vm.run(f'if not exist {remote}\\ mkdir {remote}')
if rc != 0:
    raise SystemExit('mkdir failed: ' + out + err)
for binary in binaries:
    vm.push(str(binary), remote + '\\' + binary.name)
# Check again after uploads, directly before launching the test.
rc, out, err = vm.run('tasklist')
if rc != 0 or re.search(r'(?im)^\s*(runtime|ghostty-vt-test|ghostty-vt-c-test|oom-launcher|oom-recommit)\.exe\s', out):
    raise SystemExit('VM became busy; rerun this launcher once other tests finish')
rc, out, err = vm.run(remote + r'\oom-launcher.exe', 45)
transcript = f'launcher_exit={rc}\n' + out + err
(results / 'runner.txt').write_text(transcript)
print(transcript, end='', flush=True)
vm.pull(remote + r'\child-stderr.log', str(results / 'child-stderr.log'))
vm.qga('guest-ping')
rc_after, after, err_after = vm.run('tasklist')
(results / 'tasklist-after.txt').write_text(after + err_after)
if rc_after != 0:
    raise SystemExit('post-run tasklist failed')
if re.search(r'(?im)^\s*oom-(launcher|recommit)\.exe\s', after):
    raise SystemExit('OOM process remained after launcher exit')
print('PASS guest agent responsive; no OOM processes remain', flush=True)
raise SystemExit(0 if rc == 0 and 'PASS quota recommit panic' in out else 1)
