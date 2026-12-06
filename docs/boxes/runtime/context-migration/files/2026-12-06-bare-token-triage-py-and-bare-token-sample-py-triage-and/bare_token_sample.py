#!/usr/bin/env python3
"""Print a stratified sample of suspect bare-token rewrites with the ledger entry's heading."""
import json, os, random, re, sys, collections
S = os.path.dirname(os.path.abspath(__file__))
rows = json.load(open(os.path.join(S, "bare_token_triage.json")))
random.seed(7)
groups = collections.defaultdict(list)
for i, r in enumerate(rows):
    if r["cls"] == "suspect":
        groups[(r["repo"], r["ledger"])].append(i)
sample = []
for g, idx in sorted(groups.items()):
    byfile = collections.defaultdict(list)
    for i in idx:
        byfile[rows[i]["file"]].append(i)
    files = list(byfile)
    random.shuffle(files)
    k = 2 if len(idx) >= 10 else 1
    for f in files[:k]:
        sample.append(random.choice(byfile[f]))
cache = {}
def heading(repo, rel, tok):
    if (repo, rel) not in cache:
        try: cache[(repo, rel)] = open(os.path.join(repo, rel)).read().splitlines()
        except Exception: cache[(repo, rel)] = []
    for l in cache[(repo, rel)]:
        if re.search(r"(^#+ .*|^\|\s*)\b" + re.escape(tok) + r"\b", l):
            return l.strip()[:110]
    return "?"
part = sys.argv[1] if len(sys.argv) > 1 else "all"
n = 0
for i in sample:
    r = rows[i]
    repo = os.path.basename(r["repo"])
    if part != "all" and not re.search(part, repo):
        continue
    b = r["before"]; p = b.find(r["token"])
    win = b[max(0, p - 110): p + 60].replace("\n", " ")
    print(f"#{i} {repo} {r['file']}:{r['line']} {r['token']} -> {r['ledger'][:45]}")
    print(f"   ctx: …{win}…")
    print(f"   led: {heading(r['repo'], r['ledger_path'] or '', r['token'])}")
    n += 1
print("sampled", n, "of", len(sample))
