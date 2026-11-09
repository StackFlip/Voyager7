#!/usr/bin/env python3
"""W71: run an existing probe driver with every guest path moved under C:\\v7\\w71.
Run under `flock build/vm.lock` in the dev shell:
  scripts/w71-guest.py scripts/w70-run.py win10 scripts/w70-probe.ps1 OUT EXE --elevated -- -tag x
The drivers (w62-menu.py, w64-probe.py, w66-run.py, w68-run.py, w70-run.py) each use
their own guest directory, C:\\v7\\wNN. The owner keeps their own Voyager7 on the guests,
so W71 launches every test build from C:\\v7\\w71 only. This wrapper rewrites, in
every guest-agent call the driver makes (they all go through `virsh
qemu-agent-command`): C:\\v7\\wNN -> C:\\v7\\w71\\wNN in commands, file paths and the
text files pushed (probe scripts, task XML, cleanup batch files), and --class=WNN ->
--class=W71WNN. Binaries are pushed byte for byte. Nothing else changes.
"""
import base64
import json
import re
import runpy
import subprocess
import sys

PATH = re.compile(r'C:(\\+)v7(\\+)w(\d\d)(?!\d)', re.IGNORECASE)
CLASS = re.compile(r'--class=W(\d\d)')
TEXT = ('.ps1', '.xml', '.cmd', '.txt', '.bat')


def move(text):
    text = PATH.sub(lambda m: f'C:{m[1]}v7{m[2]}w71{m[2]}w{m[3]}' if m[3] != '71' else m[0], text)
    return CLASS.sub(r'--class=W71W\1', text)


def move_bytes(data):
    """UTF-16 task XML (small, one chunk) or UTF-8/ASCII text; the patterns are ASCII,
    so 8-bit text is rewritten as bytes and a chunk boundary never breaks decoding."""
    if data.startswith(b'\xff\xfe'):
        return b'\xff\xfe' + move(data[2:].decode('utf-16-le')).encode('utf-16-le')
    return move(data.decode('latin-1')).encode('latin-1')


handles = {}
real_run = subprocess.run


def patched(args, *rest, **kw):
    if isinstance(args, list) and args[:1] == ['virsh'] and 'qemu-agent-command' in args:
        i = args.index('qemu-agent-command') + 2
        msg = json.loads(args[i])
        name, a = msg.get('execute'), msg.get('arguments') or {}
        path = None
        if name == 'guest-exec':
            a['arg'] = [move(x) for x in a.get('arg', [])]
        elif name == 'guest-file-open':
            path = a['path'] = move(a['path'])
        elif name == 'guest-file-write' and handles.get(a['handle'], '').lower().endswith(TEXT):
            data = base64.b64decode(a['buf-b64'])
            a['buf-b64'] = base64.b64encode(move_bytes(data)).decode()
        args = list(args)
        args[i] = json.dumps(msg)
        out = real_run(args, *rest, **kw)
        if path is not None and out.returncode == 0:
            handles[json.loads(out.stdout)['return']] = path
        return out
    return real_run(args, *rest, **kw)


subprocess.run = patched
script = sys.argv[1]
sys.argv = sys.argv[1:]
runpy.run_path(script, run_name='__main__')
