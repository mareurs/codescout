"""A3 v2: pool = all box entries + docs/issues bug files. Candidates: explicit duplicate links, top embedding pairs,
words-rule pairs, random controls. Writes a3v2_pairs_blind.json (for labellers) and a3v2_key.json (source of each pair)."""
import itertools, json, os, random, re, subprocess, sys, glob
import numpy as np
from fastembed import TextEmbedding
S = sys.argv[1]; R = "/home/marius/work/claude/codescout"
random.seed(11)
STOP = set("the and for with that this from are not but its has have was were into when than then them your can may all any".split())
def words(t): return {w for w in (x.lower() for x in re.split(r"[\W_]+", t) if x) if len(w) >= 3 and w not in STOP}
def rule(a, b):
    wa, wb = words(a), words(b); s = len(wa & wb); return s >= 2 and s * 2 >= min(len(wa), len(wb))
pool = []
boxes = [l.split()[0] for l in subprocess.run(["codescout","box"],capture_output=True,text=True,cwd=R).stdout.splitlines() if re.match(r"^  \S+ \((ledger|stream)\)", l)]
for b in boxes:
    if b in ("laws", "work-streams"): continue
    for e in json.loads(subprocess.run(["codescout","box",b,"list","--all","--json"],capture_output=True,text=True,cwd=R).stdout)["entries"]:
        pool.append({"id": f"{b}/{e['key']}", "src": b, "path": e["path"], "title": e["title"], "status": e["status"], "box": b, "key": e["key"]})
for f in sorted(glob.glob(f"{R}/docs/issues/*.md")):
    head = open(f, errors="ignore").read(3000)
    m = re.search(r"^title:\s*(.+)$", head, re.M); s = re.search(r"^status:\s*(\S+)", head, re.M)
    if m: pool.append({"id": "issues/" + os.path.basename(f)[:-3], "src": "issues", "path": "docs/issues/" + os.path.basename(f), "title": m.group(1).strip().strip("'\""), "status": s.group(1) if s else "?", "box": None, "key": None})
print(len(pool), "pool", file=sys.stderr)
m = TextEmbedding("sentence-transformers/all-MiniLM-L6-v2", cache_dir="/home/marius/.cache/codescout/fastembed")
v = np.array(list(m.embed([p["title"] for p in pool]))); v /= np.linalg.norm(v, axis=1, keepdims=True)
sim = v @ v.T
n = len(pool); iu = np.triu_indices(n, 1)
order = np.argsort(-sim[iu])
def pair(i, j, why): return {"i": int(i), "j": int(j), "why": why}
picked = {}
def add(i, j, why):
    k = (min(i, j), max(i, j))
    if k not in picked: picked[k] = why
# explicit links: body says duplicate of / same as <something that resolves to a pool entry>
byname = {}
for i, p in enumerate(pool): byname[os.path.basename(p["path"]).rsplit(".", 1)[0]] = i
explicit = 0
for i, p in enumerate(pool):
    try: body = open(f"{R}/{p['path']}", errors="ignore").read()
    except Exception: continue
    for mm in re.finditer(r"(?:duplicate of|dup of|same as|duplicates|superseded by|replaced by)[^\n]{0,160}", body, re.I):
        for nm in re.findall(r"[0-9]{4}-[0-9]{2}-[0-9]{2}-[a-z0-9-]+", mm.group(0)):
            j = byname.get(nm)
            if j is not None and j != i: add(i, j, "explicit"); explicit += 1
print("explicit", explicit, file=sys.stderr)
for idx in order[:70]: add(iu[0][idx], iu[1][idx], "embed-top")
fl = [(i, j) for i, j in zip(*iu) if sim[i, j] < 0.6 and rule(pool[i]["title"], pool[j]["title"])]
for i, j in random.sample(fl, min(25, len(fl))): add(i, j, "rule-only")
ctrl = [(i, j) for i, j in zip(*iu) if sim[i, j] < 0.35 and not rule(pool[i]["title"], pool[j]["title"])]
for i, j in random.sample(ctrl, 20): add(i, j, "control")
items = list(picked.items()); random.shuffle(items)
blind, key = [], []
for n_, ((i, j), why) in enumerate(items, 1):
    a, b = pool[i], pool[j]
    blind.append({"n": n_, "a": a["title"], "b": b["title"], "pa": a["path"], "pb": b["path"], "sa": a["status"], "sb": b["status"]})
    key.append({"n": n_, "why": why, "cos": float(sim[i, j]), "rule": bool(rule(a["title"], b["title"])), "ia": a["id"], "ib": b["id"]})
json.dump(blind, open(f"{S}/a3v2_pairs_blind.json", "w"), indent=1); json.dump(key, open(f"{S}/a3v2_key.json", "w"), indent=1)
import collections; print(len(blind), collections.Counter(k["why"] for k in key), file=sys.stderr)
