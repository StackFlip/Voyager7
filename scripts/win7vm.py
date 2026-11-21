#!/usr/bin/env python3
"""Drive the Win7 test VM through the QEMU guest agent (no SSH needed).

  scripts/win7vm.py ping
  scripts/win7vm.py exec 'cmd line' [--timeout S]  runs `cmd.exe /c` as SYSTEM; prints output, exits with its code
  scripts/win7vm.py push LOCAL REMOTE              copies one file into the guest
  scripts/win7vm.py push-dir LOCAL_DIR REMOTE_DIR  copies a tree (creates directories)
  scripts/win7vm.py pull REMOTE LOCAL

Env: WIN7VM_DOMAIN (default win7), WIN7VM_URI (default qemu:///system).
cmd gotchas: qemu-ga passes `"` to cmd.exe as `\"`, which cmd does not unescape, so never quote
paths in exec command lines (use paths without spaces). `if exist X a & b` puts b inside the if,
so prefer one command per exec.
The exit code qemu-ga reports keeps only the low 8 bits: setup's 1638 (another scope already
has the product) comes back as 102, and 1618 as 82. For the full code, push a .cmd that echoes
the errorlevel and exec that (never put a percent sign in an exec line: it has crashed qemu-ga).
Don't run binaries expected to fail to load: the loader error once took qemu-ga down.
"""
import base64, json, os, subprocess, sys, time

DOM = os.environ.get("WIN7VM_DOMAIN", "win7")
URI = os.environ.get("WIN7VM_URI", "qemu:///system")
CHUNK = 48 * 1024

def qga(cmd, args=None, timeout=60):
    msg = {"execute": cmd}
    if args is not None:
        msg["arguments"] = args
    out = subprocess.run(["virsh", "-c", URI, "qemu-agent-command", DOM, json.dumps(msg),
                          "--timeout", str(timeout)], capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"qga {cmd} failed: {out.stderr.strip()}")
    return json.loads(out.stdout)["return"]

def run(cmdline, wait_s=900):
    pid = qga("guest-exec", {"path": "cmd.exe", "arg": ["/c", cmdline], "capture-output": True})["pid"]
    t0 = time.time()
    while True:
        st = qga("guest-exec-status", {"pid": pid})
        if st.get("exited"):
            break
        if time.time() - t0 > wait_s:
            raise SystemExit(f"timeout after {wait_s}s waiting for guest pid {pid}")
        time.sleep(0.5)
    dec = lambda k: base64.b64decode(st.get(k, "")).decode("utf-8", "replace")
    return st.get("exitcode"), dec("out-data"), dec("err-data")

def push(local, remote):
    data = open(local, "rb").read()
    h = qga("guest-file-open", {"path": remote, "mode": "wb"})
    try:
        for i in range(0, len(data), CHUNK):
            qga("guest-file-write", {"handle": h, "buf-b64": base64.b64encode(data[i:i + CHUNK]).decode()})
    finally:
        qga("guest-file-close", {"handle": h})
    return len(data)

def push_dir(local_dir, remote_dir):
    n = 0
    for root, dirs, files in os.walk(local_dir):
        rel = os.path.relpath(root, local_dir)
        rdir = remote_dir if rel == "." else remote_dir + "\\" + rel.replace("/", "\\")
        if " " in rdir:
            raise SystemExit(f"remote path has a space (unsupported, see module doc): {rdir}")
        run(f"mkdir {rdir} 2>nul")
        for f in files:
            push(os.path.join(root, f), rdir + "\\" + f); n += 1
    return n

def pull(remote, local):
    h = qga("guest-file-open", {"path": remote, "mode": "rb"})
    buf = b""
    try:
        while True:
            r = qga("guest-file-read", {"handle": h, "count": CHUNK})
            buf += base64.b64decode(r["buf-b64"])
            if r.get("eof") or r["count"] == 0:
                break
    finally:
        qga("guest-file-close", {"handle": h})
    open(local, "wb").write(buf)
    return len(buf)

if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    op = a[0]
    if op == "ping":
        qga("guest-ping"); print("ok")
    elif op == "exec":
        wait = int(a[a.index("--timeout") + 1]) if "--timeout" in a else 900
        rc, o, e = run(a[1], wait)
        sys.stdout.write(o); sys.stderr.write(e)
        sys.exit(rc if isinstance(rc, int) else 255)
    elif op == "push":
        print(push(a[1], a[2]), "bytes")
    elif op == "push-dir":
        print(push_dir(a[1], a[2]), "files")
    elif op == "pull":
        print(pull(a[1], a[2]), "bytes")
    else:
        sys.exit(__doc__)
