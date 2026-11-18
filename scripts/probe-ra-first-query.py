#!/usr/bin/env python3
"""Time the first and the second textDocument/references on a cold rust-analyzer, and log its progress.

usage: probe-ra-first-query.py ROOT FILE T_SECONDS
Environment: POS_LINE and POS_COL (0-based, required), RUST_ANALYZER (the binary; default the one on
PATH), READY=1 (T_SECONDS is then ignored: the first query waits until an `Indexing` progress end was
seen and no progress token has been active for 15 s, for at most 300 s).

What it counts: `first.took_s` and `second.took_s` are the seconds from sending the request to its
answer. `n` is the number of locations, null when the server answered with no result. `ends` lists the
end of each progress token in seconds since the start; `ready_at` (READY=1) is when the wait ended.
Blind spots: the options are rust-analyzer's defaults, which is what codescout sends, so check-on-save
runs. A cold `target/` adds a long compile-time-deps phase: remove it before each run for a fair cold
start. One file and one symbol: the first query on another symbol is not measured. Load from other
sessions changes every number and the script does not record it: read /proc/loadavg beside it. A
server killed with SIGKILL leaves its `cargo check` child running.
"""
import json, os, shutil, subprocess, sys, threading, time

if len(sys.argv) < 4 or sys.argv[1] in ("-h", "--help"):
    print(__doc__)
    sys.exit(0 if sys.argv[1:2] in (["-h"], ["--help"]) else 2)
RA = os.environ.get("RUST_ANALYZER") or shutil.which("rust-analyzer") or "rust-analyzer"
root, file_, wait_s = sys.argv[1], sys.argv[2], float(sys.argv[3])
proc = subprocess.Popen([RA], cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=open("/dev/shm/first_query_probe.stderr", "w"), bufsize=0)
lock = threading.Lock()
responses, titles, timeline, active = {}, {}, [], set()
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
        elif m.get("method") == "$/progress":
            p = m["params"]
            v = p.get("value", {})
            tok = str(p.get("token"))
            if v.get("kind") == "begin":
                titles[tok] = v.get("title")
                active.add(tok)
                timeline.append((round(time.time() - t0, 1), "begin", v.get("title")))
            elif v.get("kind") == "end":
                active.discard(tok)
                timeline.append((round(time.time() - t0, 1), "end", titles.get(tok)))


threading.Thread(target=reader, daemon=True).start()
uri = "file://" + root
send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
    "processId": os.getpid(), "rootUri": uri,
    "workspaceFolders": [{"uri": uri, "name": os.path.basename(root)}],
    "capabilities": {"window": {"workDoneProgress": True}, "workspace": {"workspaceFolders": True}}}})
while 1 not in responses:
    time.sleep(0.05)
send({"jsonrpc": "2.0", "method": "initialized", "params": {}})

if os.environ.get("READY") == "1":
    # Ready = an Indexing end was seen and no progress token has been active for 15 s.
    last_busy = time.time()
    ready_at = None
    while time.time() - t0 < 300:
        if active:
            last_busy = time.time()
        indexed = any(k == "end" and ti == "Indexing" for (_, k, ti) in timeline)
        if indexed and not active and time.time() - last_busy >= 15:
            ready_at = round(time.time() - t0, 1)
            break
        time.sleep(0.5)
    print(json.dumps({"ready_at": ready_at, "load": open("/proc/loadavg").read().split()[0]}), flush=True)
else:
    time.sleep(wait_s)
td = {"uri": "file://" + file_}
send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
    "uri": td["uri"], "languageId": "rust", "version": 1, "text": open(file_, encoding="utf-8").read()}}})
pos = {"line": int(os.environ["POS_LINE"]), "character": int(os.environ["POS_COL"])}
out = {"T": wait_s}
for rid, label in ((201, "first"), (202, "second")):
    q0 = time.time()
    send({"jsonrpc": "2.0", "id": rid, "method": "textDocument/references",
          "params": {"textDocument": td, "position": pos, "context": {"includeDeclaration": True}}})
    while rid not in responses and time.time() - q0 < 120:
        time.sleep(0.02)
    r = responses.get(rid)
    res = r[1].get("result") if r else None
    out[label] = {"took_s": round(r[0] - q0, 2) if r else None,
                  "n": len(res) if isinstance(res, list) else None}
out["progress_at_query"] = [e for e in timeline if e[0] <= wait_s + 0.5][-3:]
out["ends"] = [(t, ti) for (t, k, ti) in timeline if k == "end"]
print(json.dumps(out), flush=True)
proc.terminate()
