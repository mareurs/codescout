#!/usr/bin/env python3
"""Poll textDocument/rename on a cold rust-analyzer every 0.5 s and print each change of the answer.

usage: probe-ra-rename.py ROOT FILE
Environment: POS_LINE and POS_COL (0-based, required), RUST_ANALYZER (the binary; default the one on PATH).

What it counts: one JSON line each time the answer changes. `t` is the seconds since the start when
that request was sent, `took_s` how long the server held it, `state` the error code and message, or
("OK", the number of edits). It stops at the first OK or after 120 s.
Blind spots: rename never writes here, the WorkspaceEdit is only counted. The options are
rust-analyzer's defaults. `didOpen` is sent first, as codescout does. One symbol only. A server killed
with SIGKILL leaves its `cargo check` child running.
"""
import json, os, shutil, subprocess, sys, threading, time

if len(sys.argv) < 3 or sys.argv[1] in ("-h", "--help"):
    print(__doc__)
    sys.exit(0 if sys.argv[1:2] in (["-h"], ["--help"]) else 2)
RA = os.environ.get("RUST_ANALYZER") or shutil.which("rust-analyzer") or "rust-analyzer"
root, file_ = sys.argv[1], sys.argv[2]
proc = subprocess.Popen([RA], cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=open("/dev/shm/rename_probe.stderr", "w"), bufsize=0)
lock = threading.Lock()
responses = {}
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
        if "id" in m and "method" in m:
            res = [None] * len(m.get("params", {}).get("items", [])) if m["method"] == "workspace/configuration" else None
            send({"jsonrpc": "2.0", "id": m["id"], "result": res})
        elif "id" in m:
            responses[m["id"]] = (time.time(), m)


threading.Thread(target=reader, daemon=True).start()
uri = "file://" + root
send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
    "processId": os.getpid(), "rootUri": uri,
    "workspaceFolders": [{"uri": uri, "name": os.path.basename(root)}],
    "capabilities": {"window": {"workDoneProgress": True}, "workspace": {"workspaceFolders": True}}}})
while 1 not in responses:
    time.sleep(0.05)
send({"jsonrpc": "2.0", "method": "initialized", "params": {}})
send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
    "uri": "file://" + file_, "languageId": "rust", "version": 1,
    "text": open(file_, encoding="utf-8").read()}}})
pos = {"line": int(os.environ["POS_LINE"]), "character": int(os.environ["POS_COL"])}
td = {"uri": "file://" + file_}
last = None
rid = 200
deadline = time.time() + 120
while time.time() < deadline:
    rid += 1
    q0 = time.time()
    send({"jsonrpc": "2.0", "id": rid, "method": "textDocument/rename",
          "params": {"textDocument": td, "position": pos, "newName": "lsp_root_for_x"}})
    while rid not in responses and time.time() - q0 < 60:
        time.sleep(0.02)
    r = responses.get(rid)
    m = r[1] if r else None
    err = m.get("error") if m else "no reply"
    res = m.get("result") if m else None
    state = (err.get("code"), err.get("message")) if isinstance(err, dict) else (err, None)
    if res is not None and not err:
        n = sum(len(d.get("edits", [])) for d in res.get("documentChanges", [])) or \
            sum(len(v) for v in res.get("changes", {}).values())
        state = ("OK", f"{n} edits")
    if state != last:
        print(json.dumps({"t": round(q0 - t0, 1), "took_s": round(r[0] - q0, 2) if r else None,
                          "state": state}), flush=True)
        last = state
    if state[0] == "OK":
        break
    time.sleep(0.5)
proc.kill()
