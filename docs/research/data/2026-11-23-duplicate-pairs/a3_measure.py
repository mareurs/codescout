#!/usr/bin/env python3
"""A3 measure: how often does the words rule (title_words/related_by_words of
src/memory/intent/boxes.rs, mirrored here) flag a pair of titles of one box?
Prints counts per box and writes every flagged pair to a json file."""
import itertools, json, re, subprocess, sys

STOP = set("the and for with that this from are not but its has have was were into when than then them your can may all any".split())

def words(t):  # mirror: split on non-alphanumeric, lowercase, >=3 chars, not stop word
    return {w for w in (x.lower() for x in re.split(r"[\W_]+", t) if x) if len(w) >= 3 and w not in STOP}

def related(a, b):
    wa, wb = words(a), words(b)
    s = len(wa & wb)
    return s if (s >= 2 and s * 2 >= min(len(wa), len(wb))) else None

boxes = sys.argv[1].split(",")
out = {}
for b in boxes:
    r = subprocess.run(["codescout", "box", b, "list", "--all", "--json"], capture_output=True, text=True)
    try:
        es = json.loads(r.stdout)["entries"]
    except Exception as e:
        print(b, "ERR", e, r.stdout[:200]); continue
    pairs = list(itertools.combinations(es, 2))
    flagged = []
    for x, y in pairs:
        s = related(x["title"], y["title"])
        if s:
            flagged.append({"box": b, "shared": s, "a": x["key"], "at": x["title"], "b": y["key"], "bt": y["title"]})
    out[b] = {"entries": len(es), "pairs": len(pairs), "flagged": flagged}
    print(f"{b}: {len(es)} entries, {len(pairs)} pairs, {len(flagged)} flagged")
json.dump(out, open(sys.argv[2], "w"), indent=1)
