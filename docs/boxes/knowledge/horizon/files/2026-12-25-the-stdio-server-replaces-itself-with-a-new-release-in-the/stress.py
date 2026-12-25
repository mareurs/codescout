import json, os, subprocess, sys, threading, time, collections
N = 1000
p = subprocess.Popen([sys.executable, "-I", "launch.py", os.path.expanduser("~/.cargo/bin/codescout"), "start"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0, env={**os.environ, "SWAPS": "3", "SWAP_AFTER": "200", "CLAUDE_CODE_SESSION_ID": "probe-swap"})
def s(m): p.stdin.write((json.dumps(m) + "\n").encode())
got = collections.Counter(); chg = 0; err = 0; first = threading.Event(); pace = threading.Semaphore(4); pids = []
def rd():
    global chg, err
    for l in p.stdout:
        m = json.loads(l)
        if "id" in m and "method" not in m: got[m["id"]] += 1; err += "error" in m; first.set(); (m["id"] and pace.release())
        elif m.get("method") == "notifications/tools/list_changed": chg += 1
t = threading.Thread(target=rd, daemon=True); t.start()
s({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "probe", "version": "0"}}}); first.wait(30)
s({"jsonrpc": "2.0", "method": "notifications/initialized"})
a = time.time()
for i in range(1, N + 1):
    if not pace.acquire(timeout=40): print("stalled at", i); break
    s({"jsonrpc": "2.0", "id": i, "method": "tools/list"} if i % 5 else {"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": {"name": "workspace", "arguments": {"action": "status"}}})
time.sleep(4); p.stdin.close(); p.wait(40)
print("sent", N, "answered", len(got) - 1, "twice", sum(v > 1 for v in got.values()), "errors", err, "list_changed", chg, f"{time.time()-a:.1f}s")
