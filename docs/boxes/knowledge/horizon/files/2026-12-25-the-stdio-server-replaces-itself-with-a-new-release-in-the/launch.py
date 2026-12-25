# Throwaway probe: holds the client's pipes, starts the real server as a child, and changes to a new child between requests.
import json, os, select, subprocess, sys, time
CMD = sys.argv[1:]; HERE = os.path.dirname(os.path.abspath(__file__))
SWAPS = int(os.environ.get("SWAPS", "1")); AFTER = int(os.environ.get("SWAP_AFTER", "1"))
log = open(os.path.join(HERE, "launch.log"), "a", buffering=1)
class Child:
    def __init__(s): s.p = subprocess.Popen(CMD, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0); s.buf = b""; s.t = time.time()
    def lines(s):
        d = os.read(s.p.stdout.fileno(), 1 << 16)
        if not d: raise SystemExit(f"child {s.p.pid} closed")
        s.buf += d; *ls, s.buf = s.buf.split(b"\n"); return ls
    def send(s, l): s.p.stdin.write(l + b"\n")
cur = Child(); new = None; init = inited = None; flight = set(); done = 0; swaps = 0; hold = []; cbuf = b""; old = []
log.write(f"launcher {os.getpid()} child {cur.p.pid}\n")
def to_child(l):
    global init, inited
    m = json.loads(l)
    if m.get("method") == "initialize": init = l
    if m.get("method") == "notifications/initialized": inited = l
    if "id" in m and "method" in m: flight.add(json.dumps(m["id"]))
    cur.send(l)
while True:
    r, _, _ = select.select([0, cur.p.stdout] + ([new.p.stdout] if new else []), [], [], 1)
    if 0 in r:
        d = os.read(0, 1 << 16)
        if not d: break
        cbuf += d; *ls, cbuf = cbuf.split(b"\n")
        for l in ls: (hold.append(l) if new and new_ready else to_child(l))
    if cur.p.stdout in r:
        for l in cur.lines():
            m = json.loads(l)
            if "id" in m and "method" not in m:
                flight.discard(json.dumps(m["id"])); done += 1
            os.write(1, l + b"\n")
        if not new and swaps < SWAPS and inited and done >= 2 + AFTER * (swaps + 1): new = Child(); new_ready = False; new.send(init)
    if new and new.p.stdout in r:
        for l in new.lines():
            if json.loads(l).get("id") == json.loads(init)["id"]: new.send(inited); new_ready = True; log.write(f"new child {new.p.pid} answered initialize after {time.time()-new.t:.2f}s\n")
    if new and new_ready and not flight:
        cur.p.stdin.close(); old.append(cur.p); cur, new = new, None; swaps += 1
        log.write(f"swap {swaps}: {old[-1].pid} -> {cur.p.pid}, held {len(hold)}\n")
        os.write(1, b'{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}\n')
        for l in hold: to_child(l)
        hold = []
    old = [p for p in old if p.poll() is None]
cur.p.stdin.close(); cur.p.wait(30)
