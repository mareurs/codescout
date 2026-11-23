#!/usr/bin/env python3
"""A3: build ~40 title pairs for the user to label same/distinct.
14 flagged by the words rule, 14 near misses (not flagged, 1+ shared word), 12 controls (0 shared).
Shuffled with a fixed seed. The rule's verdict goes to a separate key file, not to the labelling file."""
import itertools, json, random, re, subprocess, sys
STOP = set("the and for with that this from are not but its has have was were into when than then them your can may all any".split())
def words(t): return {w for w in (x.lower() for x in re.split(r"[\W_]+", t) if x) if len(w) >= 3 and w not in STOP}
def verdict(a, b):
    wa, wb = words(a), words(b); s = len(wa & wb)
    return s, min(len(wa), len(wb)), (s >= 2 and s * 2 >= min(len(wa), len(wb)))
random.seed(7)
flagged, near, ctrl = [], [], []
for bx in "adr,bugs,debug,frictions,horizon,residuals,laws".split(","):
    es = json.loads(subprocess.run(["codescout", "box", bx, "list", "--all", "--json"], capture_output=True, text=True).stdout)["entries"]
    for x, y in itertools.combinations(es, 2):
        s, m, f = verdict(x["title"], y["title"])
        rec = {"box": bx, "a": x["title"], "b": y["title"], "ka": x["key"], "kb": y["key"], "shared": s, "min": m, "flag": f}
        if f: flagged.append(rec)
        elif s >= 1 and m and s / m >= 0.34: near.append(rec)
        elif s == 0: ctrl.append(rec)
pick = random.sample(flagged, 14) + random.sample(near, 14) + random.sample(ctrl, 12)
random.shuffle(pick)
print(len(flagged), len(near), len(ctrl), file=sys.stderr)
out = sys.argv[1]
lines = ["# Title pairs: same or distinct?", "",
 "Label each pair `same` (one entry should be edited, not a second filed) or `distinct` (two real entries). Write the label after `=>`.", ""]
for i, p in enumerate(pick, 1):
    lines += [f"## {i} ({p['box']})", f"- A: {p['a']}", f"- B: {p['b']}", "=> ", ""]
open(out + ".md", "w").write("\n".join(lines))
json.dump([{"n": i, **p} for i, p in enumerate(pick, 1)], open(out + ".key.json", "w"), indent=1)
