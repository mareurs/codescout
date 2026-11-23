import json, sys, collections
S = sys.argv[1]
key = {k["n"]: k for k in json.load(open(f"{S}/a3v2_key.json"))}
blind = {b["n"]: b for b in json.load(open(f"{S}/a3v2_pairs_blind.json"))}
lab = {}
for part in range(3):
    ls = json.load(open(f"{S}/a3v2_labels_part{part}.json"))
    items = json.load(open(f"{S}/a3v2_part{part}.json"))
    for l, it in zip(sorted(ls, key=lambda x: x["n"]), sorted(items, key=lambda x: x["n"])): lab[it["n"]] = l
assert len(lab) == len(key), (len(lab), len(key))
def feedback_pair(n):  # a feedback finding and the issue filed from it: a pipeline link, not an agent duplicate
    k = key[n]; s = {k["ia"].split("/")[0], k["ib"].split("/")[0]}
    return s == {"albert-feedback", "issues"}
rows = []
for n, k in key.items():
    rows.append({"n": n, "label": lab[n]["label"], "cos": k["cos"], "rule": k["rule"], "why": k["why"], "fb": feedback_pair(n), "ia": k["ia"], "ib": k["ib"]})
c = collections.Counter((r["label"], r["fb"]) for r in rows); print("labels (label, feedback-issue pair):", dict(c))
def score(rs, name):
    pos = [r for r in rs if r["label"] == "same"]
    print(f"\n== {name}: {len(rs)} pairs, {len(pos)} same, {sum(r['label']=='related' for r in rs)} related")
    tp = sum(r["rule"] for r in pos); fp = sum(r["rule"] and r["label"] != "same" for r in rs)
    print(f"words rule: flags {tp+fp}, TP {tp}, FP {fp}, FN {len(pos)-tp}; precision {tp/max(tp+fp,1):.2f} recall {tp/max(len(pos),1):.2f}")
    for t in (0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8):
        tp = sum(r["cos"] >= t for r in pos); fp = sum(r["cos"] >= t and r["label"] != "same" for r in rs)
        print(f"cos>={t}: flags {tp+fp}, TP {tp}, FP {fp}, precision {tp/max(tp+fp,1):.2f} recall {tp/max(len(pos),1):.2f}")
    # AUC cos
    neg = [r for r in rs if r["label"] != "same"]
    auc = sum((p["cos"] > q["cos"]) + 0.5 * (p["cos"] == q["cos"]) for p in pos for q in neg) / max(len(pos) * len(neg), 1)
    print(f"AUC of cosine, same vs rest: {auc:.2f}")
score(rows, "all")
score([r for r in rows if not r["fb"]], "without feedback-issue pairs")
print("\nby candidate source (label counts):")
for w in ("explicit", "embed-top", "rule-only", "control"):
    print(w, dict(collections.Counter(r["label"] for r in rows if r["why"] == w)))
print("\nsame pairs:")
for r in sorted(rows, key=lambda r: -r["cos"]):
    if r["label"] == "same": print(f"#{r['n']:<3} cos {r['cos']:.2f} rule={'Y' if r['rule'] else '-'} fb={'Y' if r['fb'] else '-'} {r['why']:9} {r['ia'][:40]} | {r['ib'][:40]}")
json.dump(rows, open(f"{S}/a3v2_scored.json", "w"), indent=1)
