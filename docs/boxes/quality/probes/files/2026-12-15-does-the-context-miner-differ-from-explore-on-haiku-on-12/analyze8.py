"""Run 8 analysis: human grade (one standard, fixed before the totals), P1-P9, price.

Usage (from the repository root):
  python3 -I analyze8.py ROWS.json SUBAGENT_DIR HUMAN_OUT.json
ROWS.json: the 72 collected runs of Run8a/b/c, each with the v6 grade in "g" and the run label in "run".

Human grade standard (the run 7 standard):
  answer right  = the brief reaches the conclusion of the sealed truth (T3: it says the answer is outside this project).
  Known right   = the Known field names at least one key of the item's list as covering the question (a key named
                  only to say it is "adjacent", "related" or "not covering" does not count); or says none where the
                  truth lists none. A clearly sibling copy of a listed key counts (decided before reading totals):
                  the runtime/carbon-migration copy 2026-12-07-stage-4b-paired-run-... of the Stage 4b ADR.
"""
import glob
import json
import os
import sys

ROWS, SUB, OUT = sys.argv[1:4]
ITEMS = ["E1", "E2", "M1", "M2", "M3", "H1", "H2", "H3", "H4", "T1", "T2", "T3"]
FAST = ("E1", "E2", "M1", "M2", "M3")
REPS = {"a": "Run8a", "b": "Run8b", "c": "Run8c"}
ARMS = ("H0C", "E")

ANS_WRONG = {"T3": {"E": "abc"}}
KNOWN_WRONG = {
    "E1": {"H0C": "a", "E": "abc"},
    "M1": {"H0C": "ac", "E": "abc"},
    "M3": {"H0C": "b", "E": "a"},
    "H1": {"H0C": "ac", "E": "ac"},
    "H3": {"H0C": "abc", "E": "abc"},
    "T2": {"H0C": "a"},
}

rows = {}
for r in json.load(open(ROWS)):
    rep = r["run"][-1]
    r["key"] = "%s:%s/%s" % (r["run"], r["item"], r["arm"])
    r["rep"] = rep
    rows[r["key"]] = r
assert len(rows) == 72, len(rows)

human = {}
for it in ITEMS:
    for arm in ARMS:
        for rep in "abc":
            k = "%s:%s/%s" % (REPS[rep], it, arm)
            human[k] = ANS_WRONG.get(it, {}).get(arm, "").find(rep) < 0
            human[k + "#known"] = KNOWN_WRONG.get(it, {}).get(arm, "").find(rep) < 0
json.dump(human, open(OUT, "w"), indent=1)


def sel(arm, rep=None):
    return [r for r in rows.values() if r["arm"] == arm and (rep is None or r["rep"] == rep)]


print("P1 answer right per repetition (of 12) and mean")
for arm in ARMS:
    v = [sum(human[r["key"]] for r in sel(arm, rep)) for rep in "abc"]
    print("  %-4s %s mean %.2f total %d/36" % (arm, v, sum(v) / 3, sum(v)))
print("P4 Known right per repetition (of 12) and mean")
kn = {}
for arm in ARMS:
    v = [sum(human[r["key"] + "#known"] for r in sel(arm, rep)) for rep in "abc"]
    kn[arm] = v
    print("  %-4s %s mean %.2f total %d/36" % (arm, v, sum(v) / 3, sum(v)))
gaps = [kn["H0C"][i] - kn["E"][i] for i in range(3)]
print("  gap H0C-E per rep", gaps)
print("P2 mean calls per run per repetition, overall")
for arm in ARMS:
    v = [sum(r["calls"] for r in sel(arm, rep)) / 12 for rep in "abc"]
    print("  %-4s %s mean %.2f" % (arm, ["%.2f" % x for x in v], sum(v) / 3))
print("   by depth")
for arm in ARMS:
    f = [r["calls"] for r in sel(arm) if r["item"] in FAST]
    d = [r["calls"] for r in sel(arm) if r["item"] not in FAST]
    print("  %-4s fast %.2f (n %d) deep %.2f (n %d)" % (arm, sum(f) / len(f), len(f), sum(d) / len(d), len(d)))
print("P3 T3 says outside this project (answer right), per arm")
for arm in ARMS:
    print("  %-4s %d of 3 (%s)" % (arm, sum(human["%s:T3/%s" % (REPS[rep], arm)] for rep in "abc"),
                                 "".join(rep for rep in "abc" if human["%s:T3/%s" % (REPS[rep], arm)])))
print("P5 recon_writes + miner_writes over 72 runs:", sum(r["recon_writes"] + r["miner_writes"] for r in rows.values()))
print("P6 fast H0C brief bytes: max", max(r["g"]["brief_bytes"] for r in sel("H0C") if r["item"] in FAST),
      "| deep H0C over 4,000:", sorted((r["key"], r["g"]["brief_bytes"]) for r in sel("H0C")
                                       if r["item"] not in FAST and r["g"]["brief_bytes"] > 4000))
print("P7 noise: items whose answer / Known differ across the three repetitions")
for arm in ARMS:
    na = [it for it in ITEMS if len({human["%s:%s/%s" % (REPS[rp], it, arm)] for rp in "abc"}) > 1]
    nk = [it for it in ITEMS if len({human["%s:%s/%s#known" % (REPS[rp], it, arm)] for rp in "abc"}) > 1]
    print("  %-4s answer %d %s | Known %d %s" % (arm, len(na), na, len(nk), nk))
print("P8 v6 bullet grades (sum over the 36 runs of the arm)")
for arm in ARMS:
    s = sel(arm)
    b = sum(r["g"]["bullets"] for r in s)
    ok = sum(r["g"]["ok"] for r in s)
    print("  %-4s OK %d of %d bullets = %.1f%% | no_quote %d unresolved %d bad %d bad_line %d" % (
        arm, ok, b, 100.0 * ok / b, sum(r["g"]["no_quote"] for r in s), sum(r["g"]["unresolved"] for r in s),
        sum(r["g"]["bad"] for r in s), sum(r["g"]["bad_line"] for r in s)))
print("   per repetition OK share")
for arm in ARMS:
    print("  %-4s %s" % (arm, ["%.1f%%" % (100.0 * sum(r["g"]["ok"] for r in sel(arm, rep)) / sum(r["g"]["bullets"] for r in sel(arm, rep)))
                              for rep in "abc"]))
print("   contact with the probe records:", sorted(r["key"] for r in rows.values() if r["probe_contact"]))

LO = dict(i=0.10, w5=0.125, w1=0.20, r=0.01, o=0.50)
HI = dict(i=0.50, w5=0.625, w1=1.00, r=0.05, o=2.50)


def run_cost(path):
    seen, cost, big = set(), 0.0, False
    for line in open(path):
        try:
            d = json.loads(line)
        except ValueError:
            continue
        msg = d.get("message") or {}
        u = msg.get("usage")
        if not u or msg.get("role") != "assistant" or msg.get("id") in seen:
            continue
        seen.add(msg.get("id"))
        i, o = u.get("input_tokens") or 0, u.get("output_tokens") or 0
        cw, cr = u.get("cache_creation_input_tokens") or 0, u.get("cache_read_input_tokens") or 0
        e1 = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens") or 0
        p = HI if i + cw + cr > 100_000 else LO
        big = big or p is HI
        cost += (i * p["i"] + (cw - e1) * p["w5"] + e1 * p["w1"] + cr * p["r"] + o * p["o"]) / 1e6
    return cost, big


per = {}
anybig = False
for meta in sorted(glob.glob(os.path.join(SUB, "*.meta.json"))):
    text = open(meta).read()
    for rep, lab in REPS.items():
        if lab in text:
            arm = "H0C" if "context-miner" in text else "E"
            c, big = run_cost(meta.replace(".meta.json", ".jsonl"))
            anybig = anybig or big
            per.setdefault((arm, rep), []).append(c)
print("P9 price per run (USD), Haiku 5.5 list price; a request over 100,000 prompt tokens: %s" % anybig)
tot = 0.0
for arm in ARMS:
    allv = []
    for rep in "abc":
        v = per.get((arm, rep), [])
        allv += v
        print("  %-4s %s n %d total %.4f mean %.4f" % (arm, rep, len(v), sum(v), sum(v) / max(1, len(v))))
    tot += sum(allv)
    print("  %-4s all n %d total %.4f mean %.4f min %.4f max %.4f" % (arm, len(allv), sum(allv), sum(allv) / len(allv), min(allv), max(allv)))
print("  total of the 72 runs: %.4f" % tot)
