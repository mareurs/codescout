"""Time box verbs of two binaries: ~/.cache/kgspeed/bin/{old,new}, each in its own clone ~/.cache/kgspeed/{old,new} of one commit.

Run: python3 -I bench.py 5. Build the index first (`codescout call doc` in each clone), or leave it out to time the case without one.
The last part appends to a document in both clones before each call, so the index is behind.
"""
import os
import statistics
import subprocess
import sys
import time

W = os.path.expanduser("~/.cache/kgspeed")
N = int(sys.argv[1])
K = "2026-12-07-codescout-publishes-a-versioned-read-contract-for-box"
V = {
    "open": [],
    "decisions": ["decisions"],
    "decisions --judged": ["decisions", "--judged"],
    "find": ["find", "versioned read contract"],
    "show adr": ["knowledge/adr", "show", K],
    "list bugs": ["quality/bugs", "list"],
    "check root": ["check"],
    "check frictions": ["quality/frictions", "check"],
    "check bugs": ["quality/bugs", "check"],
    "check --garden": ["check", "--garden"],
    "graph adr": ["knowledge/adr", "graph", K],
    "list --ready": ["runtime/work-streams", "list", "--ready"],
}
ONLY_NEW = {"check --garden", "graph adr", "list --ready"}
R = {}


def run(side, args):
    env = {k: v for k, v in os.environ.items() if not k.startswith("CODESCOUT_BOX")}
    before, t = os.times(), time.monotonic()
    p = subprocess.run([f"{W}/bin/{side}", "box", *args], cwd=f"{W}/{side}", env=env,
                       capture_output=True, text=True, timeout=600)
    wall, after = time.monotonic() - t, os.times()
    cpu = after.children_user + after.children_system - before.children_user - before.children_system
    return wall, cpu, p.returncode, len(p.stdout), p.stderr[-160:]


print("load", os.getloadavg(), flush=True)
for side in ("old", "new"):
    w, c, rc, _, e = run(side, ["list"])
    print("cold", side, "wall", round(w, 1), "cpu", round(c, 1), "rc", rc, flush=True)
for i in range(N):
    for v, a in V.items():
        for side in ("old", "new") if i % 2 else ("new", "old"):
            if side == "old" and v in ONLY_NEW:
                continue
            R.setdefault((v, side), []).append(run(side, a))
for v in V:
    for side in ("old", "new"):
        x = R.get((v, side))
        if x:
            err = x[-1][4].strip()[:100] if x[-1][2] not in (0, 1) else ""
            print(f"{v:20}{side}  wall med {statistics.median(a[0] for a in x):6.2f} max {max(a[0] for a in x):6.2f}"
                  f"  cpu med {statistics.median(a[1] for a in x):6.2f}  rc {sorted({a[2] for a in x})}"
                  f"  bytes {x[-1][3]}  {err}", flush=True)
print("load", os.getloadavg())
# Third state: the index exists but is one uncommitted edit behind (the usual state while sessions work).
print("== stale index: one document edited before each call (codescout corpus)", flush=True)
R3 = {}
DOC = "docs/boxes/quality/bugs/2026-12-20-three-of-eleven-sigabrt-cores-of-codescout-have-no-crash-log.md"
for i in range(3):
    for v in ("open", "decisions", "find", "show adr", "check root", "check frictions"):
        for side in ("old", "new"):
            with open(f"{W}/{side}/{DOC}", "a") as f:
                f.write(f"\nbench {i} {v}\n")
            R3.setdefault((v, side), []).append(run(side, V[v]))
for (v, side), x in R3.items():
    print(f"{v:20}{side}  wall med {statistics.median(a[0] for a in x):6.2f} max {max(a[0] for a in x):6.2f}  cpu med {statistics.median(a[1] for a in x):6.2f}  rc {sorted({a[2] for a in x})}", flush=True)
print("load", os.getloadavg())
