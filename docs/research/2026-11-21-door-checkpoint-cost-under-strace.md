# The door's checkpoint call under strace: its cost is its fsyncs, and the 200 to 520 ms stall did not reproduce

Date: 2026-11-21. Question: the residual `2026-11-19-the-door-s-checkpoint-shows-one-slow-call-in-about-400-200` said that about 1 door call in 400 takes 200 to 520 ms when the bounded checkpoint runs, and guessed a synced fsync on btrfs under load. Is the guess right?

## Method

- Binary: `codescout` from `PATH`, which resolves to a symbolic link to `/home/marius/work/claude/codescout/target/release/codescout`. That file is a release build of the main checkout, mtime 2026-11-21 09:38:07 (+0200). The build does not record its source commit. It contains the string `wal_autocheckpoint` twice, as the lean build of measurement 3 did (`strings | grep -c`). The door wrote a `call:doc` row in a smoke call, so it is a build with door usage.
- Projects: one scratch project per file system, made by `ckpt_setup.py` below: a git repository, one document, and an empty `usage.db` in WAL mode with the schema and `user_version` of the real one (read with `mode=ro`; no row of the real database is copied). One on btrfs (`/home/marius/.cache`, NVMe) and one on tmpfs (`/dev/shm`) as the control where fsync costs nothing.
- Calls: 1200 per file system of `codescout call doc '{"action":"find","kind":"spec","limit":1}' --project <scratch>` with `XDG_DATA_HOME=<isolated catalog>` and `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`. Each call ran under `strace -f -T --seccomp-bpf -e trace=fsync,fdatasync,ftruncate,sync_file_range`, so only those calls stop the process. The script records the wall time of the call, the size of `usage.db-wal` before and after (a call after which the log is smaller ran a checkpoint) and every traced syscall with its duration.
- A pilot of 30 calls ran first, to check the parse. Nothing was filtered afterwards: all 2400 calls are in the numbers.

## Result

| | btrfs | tmpfs |
|---|---|---|
| calls, exit code not 0 | 1200, 0 | 1200, 0 |
| median / p90 / max wall (ms) | 65.6 / 69.1 / 109.1 | 64.5 / 67.2 / 215.4 |
| calls with a checkpoint | 5 (calls 242, 477, 711, 945, 1176) | 5 (calls 245, 484, 722, 958, 1192) |
| log size at the checkpoint | 4 181 832 to 4 194 192 bytes, then 0 | the same range, then 0 |
| wall of the checkpoint calls (ms) | 109.1, 91.2, 89.7, 85.2, 81.9 | 64.3, 65.7, 157.9, 65.6, 64.0 |
| fsync calls in the whole run | 15, all inside the 5 checkpoint calls; median 8.47 ms, max 14.79 ms | 15, the same places; median 0.01 ms, max 0.96 ms |
| calls over median + 100 ms | 0 | 3 (calls 723, 728, 731) |

Each checkpoint call made three fsyncs. On btrfs their sum was 41.3, 17.4, 18.7, 17.2 and 16.7 ms; the checkpoint calls were 43.5, 25.6, 24.1, 19.6 and 16.3 ms above the median. The fsyncs account for most of the excess, and the rest is under 10 ms (the page copy and the truncate). On tmpfs, where an fsync takes 0.01 ms, four of the five checkpoint calls cost the median.

## What it says

1. **The cost of a checkpoint call is its fsyncs.** On btrfs it is +16 to +44 ms, once per 234 to 235 calls: about 0.1 to 0.2 ms per call on average. On tmpfs it is zero. This agrees with the likeliest cause named in the residual.
2. **The stall of 200 to 520 ms did not reproduce.** On btrfs no call of 1200 was more than 44 ms above the median. If the rate were 1 in 400, 3 stalls would be expected in 1200 calls, and none has a probability of about 5 % (e^-3). That is evidence against the rate at this load on this host, not proof that the stall does not exist.
3. **The four slow calls that did occur are not the checkpoint.** All four are on tmpfs and lie in one window of ten calls (722 to 731): one checkpoint call (157.9 ms) and three ordinary calls (215.4, 175.9 and 176.6 ms). None has a traced syscall over 1.7 ms. A short slowdown of the host explains them better than the door does.

## Limits

- The load average was not recorded during the run. It was read right after: 10.03, 8.95, 8.97 (1, 5 and 15 minutes). The measurement in the residual saw a load of 12 to 35, so this run is on a quieter host, and a stall that needs heavy load would not appear.
- One run per file system. `strace` adds a fixed cost to each call (the median is 65 ms here and about 40 ms for the same call without it in measurement 3), and its stops can hide a stall of the same size.
- The database is empty, so the checkpoint copies only the pages the door wrote. A checkpoint over the 441 MB real database was not measured here.
- The call is `doc find` on a one-document project, not `doc get` as in measurement 3.
- The binary's source commit is not known; only its mtime and the lean-build string are.
- No call ran concurrently with a server writer or a reader, so the lock-holder and reader cases of measurement 3 are not repeated.

## The scripts

`ckpt_setup.py <base dir> <real usage.db>` prints the project path:

```python
#!/usr/bin/env python3
import os
import sqlite3
import subprocess
import sys

base, real = sys.argv[1], sys.argv[2]
proj = os.path.join(base, "door-ckpt-proj")
os.makedirs(os.path.join(proj, ".codescout"), exist_ok=True)
subprocess.run(["git", "init", "-q", proj], check=True)
db = os.path.join(proj, ".codescout", "usage.db")
for suffix in ("", "-wal", "-shm"):
    try:
        os.remove(db + suffix)
    except FileNotFoundError:
        pass
src = sqlite3.connect(f"file:{real}?mode=ro", uri=True)
schema = [r[0] for r in src.execute("select sql from sqlite_master where sql is not null and name not like 'sqlite_%'")]
user_version = src.execute("pragma user_version").fetchone()[0]
src.close()
dst = sqlite3.connect(db)
dst.execute("pragma journal_mode=wal")
for stmt in schema:
    dst.execute(stmt)
dst.execute(f"pragma user_version={user_version}")
dst.commit()
dst.close()
os.makedirs(os.path.join(proj, "docs"), exist_ok=True)
with open(os.path.join(proj, "docs", "a.md"), "w") as f:
    f.write("---\nkind: spec\nstatus: draft\ntitle: A\n---\n\n# A\n")
print(proj)
```

`ckpt_run.py <project> <xdg dir> <n> <label> <out dir>`:

```python
#!/usr/bin/env python3
import json
import os
import re
import statistics
import subprocess
import sys
import time

proj, xdg, n, label, out = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4], sys.argv[5]
os.makedirs(out, exist_ok=True)
wal = os.path.join(proj, ".codescout", "usage.db-wal")
env = dict(os.environ, XDG_DATA_HOME=xdg, CODESCOUT_ALLOW_TEMP_WORKSPACE="1")
trace = os.path.join(out, "trace.tmp")
cmd_tail = ["codescout", "call", "doc", '{"action":"find","kind":"spec","limit":1}', "--project", proj]
syscalls = "fsync,fdatasync,ftruncate,sync_file_range"


def wal_size():
    try:
        return os.path.getsize(wal)
    except FileNotFoundError:
        return -1


def parse(path):
    calls = []
    try:
        text = open(path).read()
    except FileNotFoundError:
        return calls
    for line in text.splitlines():
        m = re.search(r"(fsync|fdatasync|ftruncate|sync_file_range)\((.*?)\)\s+=\s+(-?\d+).*<([\d.]+)>", line)
        if m:
            calls.append({"call": m.group(1), "args": m.group(2)[:60], "ms": round(float(m.group(4)) * 1000, 2)})
    return calls


rows = []
for i in range(n):
    before = wal_size()
    t0 = time.perf_counter()
    r = subprocess.run(
        ["strace", "-f", "-T", "--seccomp-bpf", "-e", f"trace={syscalls}", "-o", trace, "--"] + cmd_tail,
        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    wall = (time.perf_counter() - t0) * 1000
    after = wal_size()
    rows.append({"i": i, "wall_ms": round(wall, 1), "wal_before": before, "wal_after": after,
                 "rc": r.returncode, "sync": parse(trace)})

json.dump(rows, open(os.path.join(out, f"{label}.json"), "w"))
walls = sorted(r["wall_ms"] for r in rows)
med = statistics.median(walls)
print(f"[{label}] n={n} rc!=0: {sum(r['rc'] != 0 for r in rows)}  median {med:.1f} ms  p90 {walls[int(n*0.9)]:.1f}  max {walls[-1]:.1f}")
ckpt = [r for r in rows if r["wal_before"] >= 0 and r["wal_after"] >= 0 and r["wal_after"] < r["wal_before"]]
slow = [r for r in rows if r["wall_ms"] > med + 100]
print(f"[{label}] log shrank on {len(ckpt)} calls (checkpoints); calls over median+100 ms: {len(slow)}")
for tag, group in (("CHECKPOINT", ckpt), ("SLOW", slow)):
    for r in group:
        syncs = "; ".join(f"{s['call']} {s['ms']}ms" for s in r["sync"]) or "no sync syscall"
        print(f"  {tag} i={r['i']} wall={r['wall_ms']}ms wal {r['wal_before']}->{r['wal_after']}  {syncs}")
```

The run printed the lines in the table above. The raw series (`btrfs.json`, `tmpfs.json`) are not kept.
