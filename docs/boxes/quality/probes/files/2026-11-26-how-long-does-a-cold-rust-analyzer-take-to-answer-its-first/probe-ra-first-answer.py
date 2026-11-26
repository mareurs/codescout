#!/usr/bin/env python3
"""Time to the first non-empty answer of a cold rust-analyzer, for one request kind.

usage: probe-ra-first-answer.py TAG ROOT FILE EXCLUDE_JSON MAX_WAIT_S
Environment: ARM=prod|nocheck|min (the options sent: prod sends none, nocheck turns check-on-save off,
min also turns build scripts and proc-macros off; default min), REQ=refs for textDocument/references
(default documentSymbol), POS_LINE and POS_COL (0-based, required with REQ=refs), DID_OPEN=1,
RUST_ANALYZER (the binary; default the one on PATH).

What it counts: one JSON line every 5 s on stdout. `answered` is true when the result is a non-empty
list, `t` is the seconds since the process started, `rss_mb` the server's resident size.
Blind spots: documentSymbol after didOpen answers from a single-file parse in 0.2 s whatever the
options, so it says nothing about the workspace load; use REQ=refs. A non-empty references answer can
be partial while the server still loads. It stops at the first answer, so the work after it (cargo
check, cache priming) is not measured. Killing the server with SIGKILL leaves its `cargo check` child
running: stop that child before removing the worktree (scripts/worktree-remove.sh --stop).
"""
import json, os, shutil, subprocess, sys, threading, time

if len(sys.argv) < 6 or sys.argv[1] in ("-h", "--help"):
    print(__doc__)
    sys.exit(0 if sys.argv[1:2] in (["-h"], ["--help"]) else 2)
RA = os.environ.get("RUST_ANALYZER") or shutil.which("rust-analyzer") or "rust-analyzer"
tag, root, file_, exclude_json, max_wait = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], float(sys.argv[5])
exclude = json.loads(exclude_json)

err = open(f"/dev/shm/ra_probe_{tag}.stderr", "w")
proc = subprocess.Popen([RA], cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=err, bufsize=0)
lock = threading.Lock()
responses, events = {}, []
t0 = time.time()


def send(msg):
    body = json.dumps(msg).encode()
    with lock:
        proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        proc.stdin.flush()


def read_msg():
    hdr = b""
    while not hdr.endswith(b"\r\n\r\n"):
        c = proc.stdout.read(1)
        if not c:
            return None
        hdr += c
    n = int([l for l in hdr.split(b"\r\n") if l.lower().startswith(b"content-length")][0].split(b":")[1])
    data = b""
    while len(data) < n:
        chunk = proc.stdout.read(n - len(data))
        if not chunk:
            return None
        data += chunk
    return json.loads(data)


def reader():
    while True:
        m = read_msg()
        if m is None:
            return
        if "id" in m and "method" in m:  # server request: answer so it never blocks
            res = None
            if m["method"] == "workspace/configuration":
                res = [None] * len(m.get("params", {}).get("items", []))
            send({"jsonrpc": "2.0", "id": m["id"], "result": res})
        elif "id" in m:
            responses[m["id"]] = m
        elif m.get("method") == "$/progress":
            v = m["params"].get("value", {})
            events.append((round(time.time() - t0, 1), v.get("kind"), v.get("title") or v.get("message")))


threading.Thread(target=reader, daemon=True).start()
uri = "file://" + root
ARM = os.environ.get("ARM", "min")
if ARM == "prod":      # what codescout sends: nothing but excludeDirs
    opts = {}
elif ARM == "nocheck":  # only check-on-save off
    opts = {"checkOnSave": False}
else:                   # min: no build scripts, no proc macros, no check
    opts = {"cargo": {"buildScripts": {"enable": False}}, "procMacro": {"enable": False},
            "checkOnSave": False}
if exclude:
    opts["files"] = {"excludeDirs": exclude}
send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
    "processId": os.getpid(), "rootUri": uri,
    "workspaceFolders": [{"uri": uri, "name": os.path.basename(root)}],
    "capabilities": {"window": {"workDoneProgress": True}, "workspace": {"workspaceFolders": True}},
    "initializationOptions": opts}})
while 1 not in responses:
    time.sleep(0.1)
send({"jsonrpc": "2.0", "method": "initialized", "params": {}})
if os.environ.get("DID_OPEN") == "1":
    send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
        "uri": "file://" + file_, "languageId": "rust", "version": 1,
        "text": open(file_, encoding="utf-8").read()}}})

def sample():
    """RSS in MB and CPU seconds (user+sys) of the notify thread, from /proc."""
    rss = notify = None
    try:
        for l in open(f"/proc/{proc.pid}/status"):
            if l.startswith("VmRSS"):
                rss = int(l.split()[1]) // 1024
        for tid in os.listdir(f"/proc/{proc.pid}/task"):
            comm = open(f"/proc/{proc.pid}/task/{tid}/comm").read().strip()
            if comm.startswith("notify-rs"):
                f = open(f"/proc/{proc.pid}/task/{tid}/stat").read().rsplit(")", 1)[1].split()
                notify = round((int(f[11]) + int(f[12])) / os.sysconf("SC_CLK_TCK"), 1)
    except OSError:
        pass
    return rss, notify


rid, answered = 10, False
while time.time() - t0 < max_wait and not answered:
    rid += 1
    q0 = time.time()
    if os.environ.get("REQ") == "refs":
        send({"jsonrpc": "2.0", "id": rid, "method": "textDocument/references",
              "params": {"textDocument": {"uri": "file://" + file_},
                         "position": {"line": int(os.environ["POS_LINE"]), "character": int(os.environ["POS_COL"])},
                         "context": {"includeDeclaration": True}}})
    else:
        send({"jsonrpc": "2.0", "id": rid, "method": "textDocument/documentSymbol",
              "params": {"textDocument": {"uri": "file://" + file_}}})
    while rid not in responses and time.time() - q0 < 20:
        time.sleep(0.05)
    r = responses.get(rid)
    res = None if r is None else r.get("result")
    err_ = None if r is None else r.get("error")
    rss, notify = sample()
    answered = bool(res)
    print(json.dumps({"tag": tag, "t": round(time.time() - t0, 1), "answered": answered,
                      "n_symbols": len(res) if isinstance(res, list) else None,
                      "result_is_null": r is not None and res is None and err_ is None,
                      "error": err_, "no_reply_20s": r is None,
                      "rss_mb": rss, "notify_cpu_s": notify,
                      "progress": events[-1] if events else None}), flush=True)
    if not answered:
        time.sleep(5)

proc.kill()
print(json.dumps({"tag": tag, "final": "answered" if answered else "never answered",
                  "elapsed": round(time.time() - t0, 1), "progress_events": len(events)}), flush=True)
