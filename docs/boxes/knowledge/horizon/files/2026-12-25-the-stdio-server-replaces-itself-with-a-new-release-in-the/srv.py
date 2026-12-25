# Throwaway probe: a stdio MCP server that replaces itself (same pid, same pipes) after an answer.
import json, os, sys, time
V = int(os.environ.get("PROBE_V", "1"))
log = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), os.environ.get("PROBE_LOG", "srv.log")), "a", buffering=1)
def send(m): os.write(1, (json.dumps(m) + "\n").encode())
def tools():
    t = [{"name": "version", "description": f"Return the server version (text from v{V}).", "inputSchema": {"type": "object", "properties": {}}}]
    if V > 1: t.append({"name": "only_in_v2", "description": "Return the secret word.", "inputSchema": {"type": "object", "properties": {}}})
    return t
log.write(f"{time.time():.1f} start v{V} pid {os.getpid()} ppid {os.getppid()}\n")
if V > 1: send({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"})
buf = b""
while True:
    while b"\n" not in buf:
        d = os.read(0, 65536)
        if not d: log.write(f"eof v{V}\n"); sys.exit()
        buf += d
    line, buf = buf.split(b"\n", 1)
    if not line.strip(): continue
    m = json.loads(line); log.write(f"v{V} <- {m.get('method')} {json.dumps(m.get('params', {}).get('name')) if m.get('params') else ''}\n")
    if "id" not in m: continue
    me = m["method"]
    if me == "initialize": r = {"protocolVersion": m["params"]["protocolVersion"], "capabilities": {"tools": {"listChanged": True}}, "serverInfo": {"name": "probe", "version": str(V)}, "instructions": f"probe v{V}"}
    elif me == "tools/list": r = {"tools": tools()}
    elif me == "tools/call": r = {"content": [{"type": "text", "text": f"v{V}, pid {os.getpid()}" if m["params"]["name"] == "version" else "marmalade"}]}
    else: send({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": me}}); continue
    send({"jsonrpc": "2.0", "id": m["id"], "result": r})
    if me == "tools/call" and V == 1 and not buf:
        log.write("exec\n"); os.environ["PROBE_V"] = "2"
        os.execv(sys.executable, [sys.executable, "-I", os.path.abspath(__file__)])
