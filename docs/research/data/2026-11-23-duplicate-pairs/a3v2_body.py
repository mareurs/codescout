import json, re, sys, collections
import numpy as np
from fastembed import TextEmbedding
S = sys.argv[1]; R = "/home/marius/work/claude/codescout"
rows = {r["n"]: r for r in json.load(open(f"{S}/a3v2_scored.json"))}
blind = {b["n"]: b for b in json.load(open(f"{S}/a3v2_pairs_blind.json"))}
def body(path, n=200):
    t = open(f"{R}/{path}", errors="ignore").read()
    if t.startswith("---"):
        e = t.find("\n---", 3); t = t[e + 4:] if e > 0 else t
    t = re.sub(r"\s+", " ", re.sub(r"^#+\s.*$", "", t, flags=re.M)).strip()
    return t[:n]
m = TextEmbedding("sentence-transformers/all-MiniLM-L6-v2", cache_dir="/home/marius/.cache/codescout/fastembed")
def cos(ta, tb):
    v = np.array(list(m.embed([ta, tb]))); v /= np.linalg.norm(v, axis=1, keepdims=True); return float(v[0] @ v[1])
for n, r in rows.items():
    b = blind[n]
    r["cos_tb"] = cos(b["a"] + ". " + body(b["pa"]), b["b"] + ". " + body(b["pb"]))
    r["cos_b"] = cos(body(b["pa"], 400), body(b["pb"], 400))
def auc(rs, f):
    pos = [r for r in rs if r["label"] == "same"]; neg = [r for r in rs if r["label"] != "same"]
    return sum((p[f] > q[f]) + 0.5 * (p[f] == q[f]) for p in pos for q in neg) / (len(pos) * len(neg))
for name, rs in (("all", list(rows.values())), ("without process links", [r for r in rows.values() if not r["fb"]])):
    print(f"\n== {name}: {sum(r['label']=='same' for r in rs)} same of {len(rs)}")
    for f in ("cos", "cos_tb", "cos_b"): print(f"AUC {f}: {auc(rs, f):.2f}")
    for f in ("cos", "cos_tb"):
        for t in (0.5, 0.6, 0.7, 0.8):
            pos = [r for r in rs if r["label"] == "same"]; tp = sum(r[f] >= t for r in pos); fl = sum(r[f] >= t for r in rs)
            print(f"{f}>={t}: flags {fl}, TP {tp}, P {tp/max(fl,1):.2f}, R {tp/len(pos):.2f}")
print("\nthe four same pairs the title cosine put lowest (no process links):")
for r in sorted([r for r in rows.values() if r["label"] == "same" and not r["fb"]], key=lambda r: r["cos"])[:5]:
    print(f"#{r['n']} title {r['cos']:.2f} -> title+body {r['cos_tb']:.2f}, body {r['cos_b']:.2f}")
json.dump(list(rows.values()), open(f"{S}/a3v2_scored2.json", "w"), indent=1)
