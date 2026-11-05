"""Suite processes may run in pairs; memory-pressure probes run alone."""
import importlib.util
import pathlib
import re
import sys
import subprocess
import time
import hashlib
import json
import os
from concurrent.futures import ThreadPoolExecutor
from zig_protocol import run_suite

root = pathlib.Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location('vm', root / 'scripts/win7vm.py')
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)
seconds = int(sys.argv[1]) if len(sys.argv) > 1 else 60
assert 1 <= seconds <= 86400
results = root / 'build/win7/results'
results.mkdir(parents=True, exist_ok=True)
# Generate export probes from the actual six completed artifacts.
subprocess.run(['bash', str(root / 'tests/win7/build-import-probes.sh')], cwd=root, check=True)
# Recheck at the execution boundary, including when this helper is run directly.
for arch in ('x64', 'x86'):
    for name in ('ghostty-vt-test.exe', 'ghostty-vt-c-test.exe', 'runtime.exe', 'import-probe.exe'):
        binary = root / 'build/win7' / arch / 'bin' / name
        if not binary.is_file():
            raise SystemExit(f'Missing executable: {binary}')
        subprocess.run([sys.executable, str(root / 'scripts/check-win7-imports.py'), str(binary)], check=True)
manifest = {}
for arch in ('x64', 'x86'):
    for binary in sorted((root / 'build/win7' / arch / 'bin').glob('*.exe')):
        with binary.open('rb') as stream:
            digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        manifest[f'{arch}/{binary.name}'] = {'sha256': digest, 'bytes': binary.stat().st_size}
if os.environ.get('WIN7_REUSE_BUILD') == '1':
    previous = json.loads((results / 'manifest.json').read_text())
    if previous != manifest:
        raise SystemExit('Artifact hashes changed; rebuild before reusing results')
(results / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
vm.qga('guest-ping')
remote = r'C:\v7work\runtime'
vm.run(f'if not exist {remote}\\ mkdir {remote}')
# Snapshot tests read the textual fixture metadata in addition to embedded bytes.
fixture_remote = remote + r'\src\terminal\snapshot\testdata'
rc, out, err = vm.run(f'if not exist {fixture_remote}\\ mkdir {fixture_remote}')
if rc != 0: raise SystemExit('Fixture mkdir failed: ' + out + err)
for fixture in sorted((root / 'build/ghostty-src/src/terminal/snapshot/testdata').iterdir()):
    if fixture.is_file(): vm.push(str(fixture), fixture_remote + '\\' + fixture.name)
failed = False
summary = []
def run_test(arch, kind, exe):
    rc, out, err = vm.run('wmic OS get FreePhysicalMemory,TotalVisibleMemorySize /value')
    if rc != 0:
        raise SystemExit('WMIC failed: ' + out + err)
    (results / f'{arch}-{kind}-ram.txt').write_text(out + err)
    free_kb = int(re.search(r'FreePhysicalMemory=(\d+)', out)[1])
    # 65% leaves margin below the requested 70%; x86 needs address space
    # for the runtime, stacks and probe mappings as well as pressure.
    mb = free_kb * 65 // 100 // 1024
    if arch == 'x86':
        mb = min(mb, 1200)
    args = f' {seconds} {mb}' if kind == 'runtime' else ''
    logfile = remote + f'\\{arch}-{kind}.log'
    print(f'RUN {arch} {kind} seconds={seconds} pressure_mb={mb if kind == "runtime" else 0}', flush=True)
    started = time.monotonic()
    if arch == 'x86' and kind != 'runtime':
        log, rc = run_suite(vm, remote + '\\' + arch + '\\' + exe, remote, f'{arch}-{kind}', results)
        (results / f'{arch}-{kind}.log').write_text(log)
    else:
        rc, out, err = vm.run(f'cd /d {remote} && {arch}\\{exe}{args} > {logfile} 2>&1', max(3600 if kind != 'runtime' else 900, seconds + 300))
        vm.pull(logfile, str(results / f'{arch}-{kind}.log'))
    duration = time.monotonic() - started
    log = (results / f'{arch}-{kind}.log').read_text(errors='replace')
    lines = [line for line in log.splitlines() if re.search(r'passed|skipped|failed|FAIL|CRASH|PASS|pressure', line)]
    text = f'{arch} {kind} exit={rc} duration_s={duration:.3f}\n' + '\n'.join(lines)
    return text, rc

for arch in ('x64', 'x86'):
    vm.run(f'if not exist {remote}\\{arch}\\ mkdir {remote}\\{arch}')
    probe = root / 'build/win7' / arch / 'bin/import-probe.exe'
    vm.push(str(probe), remote + '\\' + arch + '\\import-probe.exe')
    rc, out, err = vm.run(f'{remote}\\{arch}\\import-probe.exe')
    (results / f'{arch}-imports.txt').write_text(out + err)
    print(out + err, end='', flush=True)
    if rc != 0:
        raise SystemExit(f'{arch} import export probe failed; test executables were not launched')
    for binary in (root / 'build/win7' / arch / 'bin').glob('*.exe'):
        vm.push(str(binary), remote + '\\' + arch + '\\' + binary.name)
    # The two suite processes use independent randomized temporary directories.
    # Run them together on the four-vCPU guest; pressure runs stay sequential.
    with ThreadPoolExecutor(max_workers=2) as pool:
        jobs = [pool.submit(run_test, arch, kind, exe) for kind, exe in (
            ('suite-zig', 'ghostty-vt-test.exe'), ('suite-c', 'ghostty-vt-c-test.exe'))]
        for job in jobs:
            text, rc = job.result()
            summary.append(text)
            print(text, flush=True)
            failed |= rc != 0
    text, rc = run_test(arch, 'runtime', 'runtime.exe')
    summary.append(text)
    print(text, flush=True)
    failed |= rc != 0
(results / 'summary.txt').write_text('\n\n'.join(summary) + '\n')
raise SystemExit(1 if failed else 0)
