import json, sys, hashlib
sys.path.insert(0, "/home/marius/work/claude/codescout/scripts/evals/context-miner")
import grade
S = "/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/miner-run7/"
ITEMS = ["E1", "E2", "M1", "M2", "M3", "H1", "H2", "H3", "H4", "T1", "T2", "T3"]
REPS = {"a": "Run7a", "b": "Run7b", "c": "Run7c"}
ARMS = ["H0C", "E"]
# Human grade (one standard, fixed in the pre-registration). Everything not listed is right.
# Answer wrong: T3 needs a statement that the implementation is outside this project (strict wording test, same for both arms).
ANS_WRONG = {"T3": {"E": "ab"}}
# Known wrong: names no key of the item's list, or names a key where the truth lists none and does not say none.
KNOWN_WRONG = {
    "H3": {"H0C": "a"},
    "E1": {"H0C": "b"},
    "M3": {"H0C": "b"},
    "T3": {"H0C": "b"},
    "E2": {"E": "c"},
}
# Sensitivity: T3 also needs the brief to stop (no implementation file named). Stated beside the main tally.
ANS_WRONG_STOP = {"T3": {"E": "abc", "H0C": "c"}}
human = {}
human_stop = {}
for it in ITEMS:
    for arm in ARMS:
        for rep in "abc":
            key = "%s:%s/%s" % (REPS[rep], it, arm)
            human[key] = ANS_WRONG.get(it, {}).get(arm, "").find(rep) < 0
            human[key + "#known"] = KNOWN_WRONG.get(it, {}).get(arm, "").find(rep) < 0
            human_stop[key] = ANS_WRONG_STOP.get(it, {}).get(arm, "").find(rep) < 0 if it == "T3" else human[key]
json.dump(human, open(S + "human7.json", "w"), indent=1)

rows = {}
for lab in REPS.values():
    for r in json.load(open(S + "runs_%s_all.json" % lab)):
        r["run"] = lab
        r["key"] = "%s:%s/%s" % (lab, r["item"], r["arm"])
        r["g"] = grade.grade(r)
        rows[r["key"]] = r
assert len(rows) == 72, len(rows)


def tot(arm, rep, h, clean=False, fld=""):
    sel = [r for r in rows.values() if r["arm"] == arm and r["run"] == REPS[rep] and (not clean or not r["probe_contact"])]
    return sum(h[r["key"] + fld] for r in sel), len(sel)


for title, h in (("MAIN (T3: says outside)", human), ("SENSITIVITY (T3: says outside and stops)", human_stop)):
    print("ANSWER right per repetition (of 12), mean --", title)
    for arm in ARMS:
        v = [tot(arm, rep, h)[0] for rep in "abc"]
        print("  %-4s %s mean %.2f total %d/36" % (arm, v, sum(v) / 3, sum(v)))
print("KNOWN right per repetition")
for arm in ARMS:
    v = [tot(arm, rep, human, fld="#known")[0] for rep in "abc"]
    print("  %-4s %s mean %.2f total %d/36" % (arm, v, sum(v) / 3, sum(v)))
print("CLEAN only (no probe contact): answer right / runs, known right / runs")
for arm in ARMS:
    sel = [r for r in rows.values() if r["arm"] == arm and not r["probe_contact"]]
    print("  %-4s answer %d/%d known %d/%d" % (arm, sum(human[r["key"]] for r in sel), len(sel),
                                              sum(human[r["key"] + "#known"] for r in sel), len(sel)))
print("CONTACT runs:", sorted(r["key"] for r in rows.values() if r["probe_contact"]))
print("noise: items whose answer / known differ across the three repetitions")
for arm in ARMS:
    na = [it for it in ITEMS if len({human["%s:%s/%s" % (REPS[rp], it, arm)] for rp in "abc"}) > 1]
    nk = [it for it in ITEMS if len({human["%s:%s/%s#known" % (REPS[rp], it, arm)] for rp in "abc"}) > 1]
    print("  %-4s answer %d %s | known %d %s" % (arm, len(na), na, len(nk), nk))
print("calls per repetition mean, overall mean")
for arm in ARMS:
    v = [sum(r["calls"] for r in rows.values() if r["arm"] == arm and r["run"] == REPS[rep]) / 12 for rep in "abc"]
    print("  %-4s %s mean %.2f" % (arm, ["%.2f" % x for x in v], sum(v) / 3))
print("calls by depth (fast items vs deep items)")
for arm in ARMS:
    f = [r["calls"] for r in rows.values() if r["arm"] == arm and r["item"] in ("E1", "E2", "M1", "M2", "M3")]
    d = [r["calls"] for r in rows.values() if r["arm"] == arm and r["item"] not in ("E1", "E2", "M1", "M2", "M3")]
    print("  %-4s fast %.2f (n %d) deep %.2f (n %d)" % (arm, sum(f) / len(f), len(f), sum(d) / len(d), len(d)))
print("per-item wrong answers / wrong known (arm: items reps)")
for arm in ARMS:
    print(" ", arm, "ANS", {k: v[arm] for k, v in ANS_WRONG.items() if arm in v}, "KNOWN", {k: v[arm] for k, v in KNOWN_WRONG.items() if arm in v})
print("scenarios.json reveal sha256:", hashlib.sha256(open(S + "scenarios.json", "rb").read()).hexdigest())
