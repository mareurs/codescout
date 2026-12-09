"""What would 4 more band tasks do to the pooled code-intel verdict?
Uses the first set's per-task cost log-ratios and pass diffs; same verdict rule as analyze_pair.py."""
import collections, json, math, random, sys

ARM = {"pair-bare-1": "bare", "pair-ci-1": "ci", "pair-full-1": "full"}
d = collections.defaultdict(lambda: collections.defaultdict(list))
for l in open(sys.argv[1]):
    if not l.strip():
        continue
    r = json.loads(l)
    if str(r["reward"]).startswith("EXC"):
        continue
    d[r["task"].split("/")[-1]][ARM[r["job"]]].append((r["reward"], r["cost_usd"]))
m = lambda l, i: sum(x[i] for x in l) / len(l)
tasks = sorted(d)
LR = [math.log(m(d[t]["ci"], 1) / m(d[t]["bare"], 1)) for t in tasks]
DP = [m(d[t]["ci"], 0) - m(d[t]["bare"], 0) for t in tasks]
print("per-task ci/bare cost:", [round(math.exp(x), 2) for x in LR])
print("per-task pass diff:   ", [round(x, 2) for x in DP])


def verdict(lr, dp, rng, B=2000):
    n = len(lr); C = []; P = []
    for _ in range(B):
        idx = [rng.randrange(n) for _ in range(n)]
        C.append(math.exp(sum(lr[i] for i in idx) / n)); P.append(sum(dp[i] for i in idx) / n)
    C.sort(); P.sort()
    lo, hi = int(0.025 * B), int(0.975 * B) - 1
    clo, chi, plo, phi = C[lo], C[hi], P[lo], P[hi]
    if clo > 1.3 and not plo > 0:
        v = "KILL"
    elif (clo <= 1.0 <= chi or chi < 1.0) and not phi < 0:
        v = "KEEP"
    else:
        v = "INCONCLUSIVE"
    return v, clo, chi, math.exp(sum(lr) / n)


rng = random.Random(7)
# A) the 4 new tasks look like the first set (drawn from its per-task values)
cnt = collections.Counter(); widths = []
for _ in range(1000):
    pick = [rng.randrange(len(LR)) for _ in range(4)]
    v, clo, chi, g = verdict(LR + [LR[i] for i in pick], DP + [DP[i] for i in pick], rng)
    cnt[v] += 1; widths.append((clo, chi))
print("A) new tasks like the first set, 1000 sims:", dict(cnt))
widths.sort(key=lambda w: w[0])
print("   median pooled cost interval:", tuple(round(x, 2) for x in widths[500]))

# B) what common ratio on all 4 new tasks flips the verdict (pass diff 0 on new tasks)
for r in (0.6, 0.8, 1.0, 1.2, 1.37, 1.5, 1.6, 1.8, 2.0):
    v, clo, chi, g = verdict(LR + [math.log(r)] * 4, DP + [0.0] * 4, random.Random(7), B=10000)
    print(f"B) 4 new tasks all at x{r}: pooled x{g:.2f} [{clo:.2f}, {chi:.2f}] -> {v}")
