"""A3 round 4: held-out pairs. Thresholds fixed before labelling: T_LOW=0.62, T_HIGH=0.78 on CodeRankEmbed title+200 body chars.
Strata: above T_HIGH, between T_LOW and T_HIGH, 0.45..T_LOW (misses), words-rule/MiniLM-only, controls. No explicit-link picks.
Excludes round 2 pairs and albert-feedback<->issues process links."""
import glob, json, os, random, re, subprocess, sys, urllib.request, collections
import numpy as np
S = sys.argv[1]; R = "/home/marius/work/claude/codescout"
random.seed(23)
STOP = set("the and for with that this from are not but its has have was were into when than then them your can may all any".split())
def words(t): return {w for w in (x.lower() for x in re.split(r"[\W_]+", t) if x) if len(w) >= 3 and w not in STOP}
def rule(a, b):
    wa, wb = words(a), words(b); s = len(wa & wb); return s >= 2 and s * 2 >= min(len(wa), len(wb))
pool = []
boxes = [l.split()[0] for l in subprocess.run(["codescout","box"],capture_output=True,text=True,cwd=R).stdout.splitlines() if re.match(r"^  \S+ \((ledger|stream)\)", l)]
for b in boxes:
    if b in ("laws", "work-streams"): continue
    for e in json.loads(subprocess.run(["codescout","box",b,"list","--all","--json"],capture_output=True,text=True,cwd=R).stdout)["entries"]:
        pool.append({"id": f"{b}/{e['key']}", "src": b, "path": e["path"], "title": e["title"], "status": e["status"]})
for f in sorted(glob.glob(f"{R}/docs/issues/*.md")):
    head = open(f, errors="ignore").read(3000)
    m = re.search(r"^title:\s*(.+)$", head, re.M); s = re.search(r"^status:\s*(\S+)", head, re.M)
    if m: pool.append({"id": "issues/" + os.path.basename(f)[:-3], "src": "issues", "path": "docs/issues/" + os.path.basename(f), "title": m.group(1).strip().strip("'\""), "status": s.group(1) if s else "?"})
def body(path, n=200):
    t = open(f"{R}/{path}", errors="ignore").read()
    if t.startswith("---"):
        e = t.find("\n---", 3); t = t[e + 4:] if e > 0 else t
    return re.sub(r"\s+", " ", re.sub(r"^#+\s.*$", "", t, flags=re.M)).strip()[:n]
def embed(texts):
    out = []
    for i in range(0, len(texts), 16):
        req = urllib.request.Request("http://127.0.0.1:48081/v1/embeddings", json.dumps({"model": "CodeRankEmbed", "input": texts[i:i + 16]}).encode(), {"content-type": "application/json"})
        out += [d["embedding"] for d in json.load(urllib.request.urlopen(req, timeout=300))["data"]]
    v = np.array(out); return v / np.linalg.norm(v, axis=1, keepdims=True)
v = embed([p["title"] + ". " + body(p["path"]) for p in pool]); sim = v @ v.T
used = set()
for k in json.load(open(f"{S}/a3v2_scored3.json")):
    used.add(frozenset((k["ia"], k["ib"])))
idx = {p["id"]: i for i, p in enumerate(pool)}
n = len(pool); iu = list(zip(*np.triu_indices(n, 1)))
def ok(i, j):
    if frozenset((pool[i]["id"], pool[j]["id"])) in used: return False
    if {pool[i]["src"], pool[j]["src"]} == {"albert-feedback", "issues"}: return False
    return True
hi = [(i, j) for i, j in iu if sim[i, j] >= 0.78 and ok(i, j)]
mid = [(i, j) for i, j in iu if 0.62 <= sim[i, j] < 0.78 and ok(i, j)]
low = [(i, j) for i, j in iu if 0.45 <= sim[i, j] < 0.62 and ok(i, j)]
wr = [(i, j) for i, j in iu if sim[i, j] < 0.45 and rule(pool[i]["title"], pool[j]["title"]) and ok(i, j)]
ct = [(i, j) for i, j in iu if sim[i, j] < 0.35 and not rule(pool[i]["title"], pool[j]["title"]) and ok(i, j)]
print("strata sizes", len(hi), len(mid), len(low), len(wr), len(ct), file=sys.stderr)
pick = [(p, "hi") for p in random.sample(hi, min(35, len(hi)))] + [(p, "mid") for p in random.sample(mid, min(30, len(mid)))] + \
       [(p, "low") for p in random.sample(low, min(25, len(low)))] + [(p, "words-only") for p in random.sample(wr, min(15, len(wr)))] + [(p, "control") for p in random.sample(ct, 10)]
random.shuffle(pick)
blind, key = [], []
for k, ((i, j), st) in enumerate(pick, 1):
    a, b = pool[i], pool[j]
    blind.append({"n": k, "a": a["title"], "b": b["title"], "pa": a["path"], "pb": b["path"], "sa": a["status"], "sb": b["status"]})
    key.append({"n": k, "stratum": st, "cr_tb200": float(sim[i, j]), "rule": bool(rule(a["title"], b["title"])), "ia": a["id"], "ib": b["id"]})
json.dump(blind, open(f"{S}/a3v3_pairs_blind.json", "w"), indent=1); json.dump(key, open(f"{S}/a3v3_key.json", "w"), indent=1)
for q in range(3): json.dump(blind[q::3], open(f"{S}/a3v3_part{q}.json", "w"), indent=1)
print(len(blind), collections.Counter(s for _, s in pick), file=sys.stderr)
