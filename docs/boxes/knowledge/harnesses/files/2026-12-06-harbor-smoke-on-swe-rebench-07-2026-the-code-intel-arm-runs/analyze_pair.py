#!/usr/bin/env python3
"""Stage 4b paired run: the verdict by the analysis plan
(docs/boxes/carbon-migration/carbon-migration/2026-12-07-stage-4b-paired-run-the-verdict-reads-cost-first-by-task.md).

    python3 -I scripts/analyze_pair.py pair-all.jsonl

Input: `summarize.py` rows of the three jobs (pair-bare-1, pair-ci-1, pair-full-1), one per line.
Unit = the task. Cost: geometric mean over tasks of mean cost(arm) / mean cost(bare). Pass: mean over
tasks of pass-rate(arm) - pass-rate(bare). Intervals: bootstrap over the tasks (resample tasks, keep
each task's trials), 10,000 resamples, 95%, seed 7. EXC:* trials are not counted (they are re-run).
"""
import collections, json, math, random, sys

ARM = {"pair-bare-1": "bare", "pair-ci-1": "ci", "pair-full-1": "full"}
rows = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
d = collections.defaultdict(lambda: collections.defaultdict(list))
exc = collections.Counter()
for r in rows:
    a = ARM[r["job"]]
    if str(r["reward"]).startswith("EXC"):
        exc[a] += 1
        continue
    d[r["task"].split("/")[-1]][a].append((r["reward"], r["cost_usd"], r["codescout_calls"], r["calls"]))
m = lambda l, i: sum(x[i] for x in l) / len(l)
tasks = sorted(d)
print("EXC (re-run, not counted):", dict(exc))
random.seed(7)
for other in ("ci", "full"):
    lr = {t: math.log(m(d[t][other], 1) / m(d[t]["bare"], 1)) for t in tasks}
    dp = {t: m(d[t][other], 0) - m(d[t]["bare"], 0) for t in tasks}
    C, P = [], []
    for _ in range(10000):
        ts = [random.choice(tasks) for _ in tasks]
        C.append(math.exp(sum(lr[t] for t in ts) / len(ts)))
        P.append(sum(dp[t] for t in ts) / len(ts))
    C.sort(); P.sort()
    cost = math.exp(sum(lr.values()) / len(tasks)); ps = sum(dp.values()) / len(tasks)
    clo, chi, plo, phi = C[250], C[9750], P[250], P[9750]
    if clo > 1.3 and not plo > 0:
        verdict = "KILL"
    elif (clo <= 1.0 <= chi or chi < 1.0) and not phi < 0:
        verdict = "KEEP"
    else:
        verdict = "INCONCLUSIVE"
    print(f"{other} vs bare: cost x{cost:.3f} [{clo:.3f}, {chi:.3f}]  pass {ps:+.3f} [{plo:+.3f}, {phi:+.3f}]  -> {verdict}")
    print("  per-task cost ratio:", {t[:14]: round(math.exp(lr[t]), 2) for t in tasks})
for a in ("bare", "ci", "full"):
    al = [x for t in d for x in d[t][a]]
    print(a, f"n={len(al)} pass {m(al,0):.3f} cost/trial ${m(al,1):.3f} total ${sum(x[1] for x in al):.2f} "
          f"calls {m(al,3):.1f} codescout {m(al,2):.1f} trials-with-codescout {sum(x[2]>0 for x in al)} "
          f"cost/solved ${sum(x[1] for x in al)/sum(x[0] for x in al):.2f}")
