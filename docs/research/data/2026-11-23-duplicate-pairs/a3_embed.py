import json, sys
from fastembed import TextEmbedding
import numpy as np
S = sys.argv[1]
k = json.load(open(f"{S}/a3_labels.key.json"))
lab = {p["n"]: p["label"] for p in json.load(open(f"{S}/a3_labels_opus.json"))}
m = TextEmbedding("sentence-transformers/all-MiniLM-L6-v2", cache_dir="/home/marius/.cache/codescout/fastembed")
texts = [t for p in k for t in (p["a"], p["b"])]
v = np.array(list(m.embed(texts)))
v /= np.linalg.norm(v, axis=1, keepdims=True)
rows = []
for i, p in enumerate(k):
    rows.append((float(v[2 * i] @ v[2 * i + 1]), p["n"], lab[p["n"]], p["flag"], p["box"]))
rows.sort(reverse=True)
for c, n, l, f, b in rows:
    print(f"{c:.3f} #{n:<2} {l:8} rule={'Y' if f else '-'} {b}")
