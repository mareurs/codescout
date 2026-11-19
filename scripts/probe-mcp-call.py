#!/usr/bin/env python3
"""Call one tool of a codescout MCP server over stdio and print each answer.

usage: probe-mcp-call.py BINARY PROJECT_DIR TOOL ARGS_JSON [CALLS] [PAUSE_S]
Environment: FIRST_DELAY_S (seconds to wait after `initialized` before the first call; default 0).
Starts `BINARY start` with PROJECT_DIR as its working directory, so the project is the one the server
activates itself, then calls TOOL CALLS times, PAUSE_S apart.

What it counts: `took_s` is the seconds from sending a call to its answer. `text` is the first 900
characters of the answer.
Blind spots: the server is this script's child and is killed with SIGKILL at the end, so a language
server behind a mux stays up until the mux's idle timeout, and the next run on the same root finds it
warm: use a fresh worktree for a cold start. The script answers the server's `roots/list` with no
roots. It reads no stderr; the server's own log is /dev/shm/mcp_call_<pid>.stderr.
"""
import json, os, subprocess, sys, threading, time

if len(sys.argv) < 5 or sys.argv[1] in ("-h", "--help"):
    print(__doc__)
    sys.exit(0 if sys.argv[1:2] in (["-h"], ["--help"]) else 2)

binary, project, tool, args_json = sys.argv[1:5]
calls = int(sys.argv[5]) if len(sys.argv) > 5 else 1
pause = float(sys.argv[6]) if len(sys.argv) > 6 else 5.0

err = open(f"/dev/shm/mcp_call_{os.getpid()}.stderr", "wb")
proc = subprocess.Popen([binary, "start"], cwd=project, stdin=subprocess.PIPE,
                        stdout=subprocess.PIPE, stderr=err, bufsize=0)
lock = threading.Lock()
responses = {}


def send(msg):
    with lock:
        proc.stdin.write((json.dumps(msg) + "\n").encode())
        proc.stdin.flush()


def reader():
    for raw in iter(proc.stdout.readline, b""):
        try:
            m = json.loads(raw)
        except ValueError:
            continue
        if "method" in m and "id" in m:  # a request from the server: answer it
            if m["method"] == "roots/list":
                send({"jsonrpc": "2.0", "id": m["id"], "result": {"roots": []}})
            elif m["method"] == "ping":
                send({"jsonrpc": "2.0", "id": m["id"], "result": {}})
            else:
                send({"jsonrpc": "2.0", "id": m["id"],
                      "error": {"code": -32601, "message": "not supported"}})
        elif "id" in m:
            responses[m["id"]] = m


threading.Thread(target=reader, daemon=True).start()


def wait_for(i, limit):
    t0 = time.time()
    while i not in responses and time.time() - t0 < limit:
        time.sleep(0.05)
    return responses.get(i)


send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
    "protocolVersion": "2024-11-05", "capabilities": {},
    "clientInfo": {"name": "probe", "version": "0"}}})
if wait_for(1, 60) is None:
    print(json.dumps({"error": "no initialize answer in 60 s"}))
    proc.kill()
    sys.exit(1)
send({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}})
time.sleep(float(os.environ.get("FIRST_DELAY_S", "0")))

for n in range(calls):
    rid = 100 + n
    t0 = time.time()
    send({"jsonrpc": "2.0", "id": rid, "method": "tools/call",
          "params": {"name": tool, "arguments": json.loads(args_json)}})
    r = wait_for(rid, 120)
    took = round(time.time() - t0, 1)
    if r is None:
        print(json.dumps({"call": n + 1, "took_s": took, "error": "no answer in 120 s"}))
    else:
        result = r.get("result", r.get("error"))
        text = ""
        if isinstance(result, dict) and result.get("content"):
            text = "".join(c.get("text", "") for c in result["content"])
        print(json.dumps({"call": n + 1, "took_s": took,
                          "isError": isinstance(result, dict) and result.get("isError"),
                          "text": text[:900] if text else result}))
    if n + 1 < calls:
        time.sleep(pause)

proc.kill()
