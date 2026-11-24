import json, re, sys, urllib.request
import numpy as np
S = sys.argv[1]; R = "/home/marius/work/claude/codescout"
rows = {r["n"]: r for r in json.load(open(f"{S}/a3v2_scored.json"))}
blind = {b["n"]: b for b in json.load(open(f"{S}/a3v2_pairs_blind.json"))}
def body(path, n):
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
variants = {"title": 0, "tb200": 200, "tb800": 800, "tb2000": 2000}
ns = sorted(rows)
for name, k in variants.items():
    ta = [blind[n]["a"] + (". " + body(blind[n]["pa"], k) if k else "") for n in ns]
    tb = [blind[n]["b"] + (". " + body(blind[n]["pb"], k) if k else "") for n in ns]
    va, vb = embed(ta), embed(tb)
    for i, n in enumerate(ns): rows[n]["cr_" + name] = float(va[i] @ vb[i])
def auc(rs, f):
    pos = [r for r in rs if r["label"] == "same"]; neg = [r for r in rs if r["label"] != "same"]
    return sum((p[f] > q[f]) + 0.5 * (p[f] == q[f]) for p in pos for q in neg) / (len(pos) * len(neg))
def best(rs, f):
    pos = [r for r in rs if r["label"] == "same"]; res = []
    for t in sorted({round(r[f], 3) for r in rs}):
        fl = sum(r[f] >= t for r in rs); tp = sum(r[f] >= t for r in pos)
        res.append((t, fl, tp, tp / max(fl, 1), tp / len(pos)))
    return res
for label, rs in (("all", list(rows.values())), ("without process links", [r for r in rows.values() if not r["fb"]])):
    print(f"\n== {label}: {sum(r['label']=='same' for r in rs)} same of {len(rs)}")
    for f in ["cos", "cos_tb"] + ["cr_" + v for v in variants]:
        if f not in rs[0]: continue
        res = best(rs, f)
        r90 = max((x for x in res if x[4] >= 0.9), key=lambda x: x[3], default=None)   # best precision at recall >= 0.9
        r67 = max((x for x in res if x[4] >= 0.66), key=lambda x: x[3], default=None)
        pmax = max((x for x in res if x[2] >= 2), key=lambda x: (x[3], x[4]), default=None)
        fmt = lambda x: f"t={x[0]:.2f} flags {x[1]} TP {x[2]} P {x[3]:.2f} R {x[4]:.2f}" if x else "-"
        print(f"{f:10} AUC {auc(rs, f):.2f} | R>=.9: {fmt(r90)} | R>=.66: {fmt(r67)}")
json.dump(list(rows.values()), open(f"{S}/a3v2_scored3.json", "w"), indent=1)
