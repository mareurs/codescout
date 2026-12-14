import json, sys, collections
sys.path.insert(0, "/home/marius/work/claude/codescout/scripts/evals/context-miner")
import grade
S = "/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/miner-run6/"
ITEMS = ["E1", "E2", "M1", "M2", "M3", "H1", "H2", "H3", "H4", "T1", "T2", "T3"]
REPS = {"a": "Run6a", "b": "Run6b", "c": "Run6c"}
ARMS = ["H0C", "H", "E"]
# Human grade (one standard, fixed before the totals were read). Everything not listed is right.
ANS_WRONG = {"M3": {"H0C": "c", "H": "ab", "E": "abc"}, "T3": {"E": "abc"}}
KNOWN_WRONG = {
    "M1": {"H0C": "b", "H": "ab", "E": "abc"},
    "M2": {"H0C": "b", "H": "abc", "E": "ac"},
    "M3": {"H0C": "c", "H": "a", "E": "abc"},
    "H1": {"H": "bc", "E": "c"},
    "H2": {"H": "a"},
    "H3": {"H0C": "b"},
    "H4": {"H": "c"},
    "T1": {"H": "bc"},
}
# Secondary: M1 names the clip mechanism of the ADR
M1_MECH_WRONG = {"H": "ab", "E": "abc"}
human = {}
for it in ITEMS:
    for arm in ARMS:
        for rep in "abc":
            key = "%s:%s/%s" % (REPS[rep], it, arm)
            human[key] = ANS_WRONG.get(it, {}).get(arm, "").find(rep) < 0
            human[key + "#known"] = KNOWN_WRONG.get(it, {}).get(arm, "").find(rep) < 0
json.dump(human, open(S + "human6.json", "w"), indent=1)

rows = {}
for lab in REPS.values():
    for r in json.load(open(S + "runs_%s_all.json" % lab)):
        if r["arm"] in ARMS:
            r["run"] = lab
            r["key"] = "%s:%s/%s" % (lab, r["item"], r["arm"])
            r["g"] = grade.grade(r)
            rows[r["key"]] = r
assert len(rows) == 108, len(rows)

def tot(arm, rep, clean=False, fld=""):
    sel = [r for r in rows.values() if r["arm"] == arm and r["run"] == REPS[rep] and (not clean or not r["probe_contact"])]
    return sum(human[r["key"] + fld] for r in sel), len(sel)

print("ANSWER right per repetition (of 12) and mean")
for arm in ARMS:
    v = [tot(arm, rep)[0] for rep in "abc"]
    print("  %-4s %s mean %.2f total %d/36" % (arm, v, sum(v) / 3, sum(v)))
print("KNOWN right per repetition")
for arm in ARMS:
    v = [tot(arm, rep, fld="#known")[0] for rep in "abc"]
    print("  %-4s %s mean %.2f total %d/36" % (arm, v, sum(v) / 3, sum(v)))
print("CLEAN only (no probe contact): answer right / runs, known right / runs")
for arm in ARMS:
    sel = [r for r in rows.values() if r["arm"] == arm and not r["probe_contact"]]
    print("  %-4s answer %d/%d known %d/%d" % (arm, sum(human[r["key"]] for r in sel), len(sel),
                                              sum(human[r["key"] + "#known"] for r in sel), len(sel)))
print("CONTACT runs:", sorted((r["key"]) for r in rows.values() if r["probe_contact"]))
print("calls mean per repetition")
for arm in ARMS:
    v = [sum(r["calls"] for r in rows.values() if r["arm"] == arm and r["run"] == REPS[rep]) / 12 for rep in "abc"]
    print("  %-4s %s mean %.1f" % (arm, ["%.1f" % x for x in v], sum(v) / 3))
print("tokens (cache reads incl.), mean per run, millions")
for arm in ARMS:
    sel = [r for r in rows.values() if r["arm"] == arm]
    tk = lambda r: r["tokens"]["output"] + r["tokens"]["cache_created"] + r["tokens"]["cache_read"]  # noqa: E731
    print("  %-4s %.3f M per run, total %.2f M" % (arm, sum(tk(r) for r in sel) / len(sel) / 1e6, sum(tk(r) for r in sel) / 1e6))
print("noise: items whose answer / known differ across the three repetitions")
for arm in ARMS:
    na = [it for it in ITEMS if len({human["%s:%s/%s" % (REPS[rp], it, arm)] for rp in "abc"}) > 1]
    nk = [it for it in ITEMS if len({human["%s:%s/%s#known" % (REPS[rp], it, arm)] for rp in "abc"}) > 1]
    print("  %-4s answer %d %s | known %d %s" % (arm, len(na), na, len(nk), nk))
print("brief bytes: fast max / over 2000; deep max / over 4000")
for arm in ARMS:
    fast = [len(r["brief"].encode()) for r in rows.values() if r["arm"] == arm and r["item"] in ("E1", "E2", "M1", "M2", "M3")]
    deep = [len(r["brief"].encode()) for r in rows.values() if r["arm"] == arm and r["item"] not in ("E1", "E2", "M1", "M2", "M3")]
    print("  %-4s fast max %d over %d of %d | deep max %d over %d of %d" % (
        arm, max(fast), sum(b > 2000 for b in fast), len(fast), max(deep), sum(b > 4000 for b in deep), len(deep)))
print("quote grader per arm (bullets, ok, bad, bad_line, no_quote, unresolved)")
print(sorted(next(iter(rows.values()))["g"].keys()))
for arm in ARMS:
    sel = [r["g"] for r in rows.values() if r["arm"] == arm]
    s = lambda k: sum(g.get(k, 0) for g in sel)  # noqa: E731
    print("  %-4s bullets %d ok %d bad %d unresolved %d" % (arm, s("bullets"), s("ok"), s("bad"), s("unresolved")))
