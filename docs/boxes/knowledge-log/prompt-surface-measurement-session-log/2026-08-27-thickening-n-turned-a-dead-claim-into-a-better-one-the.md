---
kind: entry
status: done
title: Thickening n turned a dead claim into a better one — the mechanism came back stronger than it died
closed: 2026-08-27
created: 2026-08-27
entry_kind: win
status_since: 2026-08-27
archived: 2026-12-01
---

## W-21 — Thickening n turned a dead claim into a better one — the mechanism came back stronger than it died

**Valid:** dated 2026-08-27

**Observed:** 2026-08-27. Twenty runs, $7.28, taking every arm from n=2 to n=4-6.

**Pattern:** when thickening n kills a claim, **look at what replaces it before recording a
loss.** A claim that dies at higher n is often a crude version of a truer one, and the truer one
is usually more defensible than the original.

**The counterfactual, both directions.** Three published claims died ([[knowledge-log-prompt-surface-measurement-session-log:F-29]]). But the *mechanism*
behind them — the fixture's pre-registered theory that symbol navigation must win the
rename-chase bucket and lose the string-dispatch one — came back in **better** shape:

| | n=2 | n=4-6 |
|---|---|---|
| `CHASE_REQUIRED`, hinted cs vs native | 4/4 vs 0/4 | **3.17 vs 1.33** (+1.84) |
| `LEXICAL_ONLY`, hinted cs vs native | 0/4→4/4 vs 2/4 | **1.83 vs 2.33** (−0.50) |
| net total reach | +4 | **+1.0** |

At n=2 the tool looked **strictly dominant**: it swept one bucket and the other was noise. At
n=6 it shows the **trade the design predicted** — better at following a rename, worse at names
held as strings. *A tool that is better at one thing and worse at another is a more credible
finding than one that wins everywhere*, and it is the finding the fixture was built to produce.
The clean sweep was the artifact; the trade is the result.

**And thickening produced a genuinely new finding that n=2 could not have contained.** Across
6 hinted-Sonnet codescout runs, `symbols` was called in 5 of them (1-24 calls) and `references`
in 5 (1-8). Across 6 Opus codescout runs, **`symbols` was called zero times** and `references`
in only 2. Opus-codescout's `CHASE_REQUIRED` (1.33) therefore sits *below* hinted-Sonnet
codescout's (3.17) — stronger model, same tools, no other route to the filesystem. **A
navigation tool pays only when the agent chooses to navigate with it**, and a model strong
enough not to need it will not reach for it. That needed six runs per arm to see; at two it
would have read as variance.

**One method change made the difference visible**, and it is copyable: `bucket_breakdown.py` was
reporting a **union** across an arm's runs — "could this arm ever reach it". A union saturates
as n grows, so more runs would have made every arm look *better* and the arms look *more alike*,
hiding the very spread that thickening was meant to expose. Switching to per-bucket **means**
is what let n=6 speak. **A union is the wrong aggregate for anything you intend to compare.**

**Confirming data points:** this one. Related: [[knowledge-log-prompt-surface-measurement-session-log:W-19]] (staging caught defects before a headline)
and [[knowledge-log-prompt-surface-measurement-session-log:W-20]] (an unrun condition overturned a published headline) — all three are the same family:
*the cheap extra measurement is the one that changes the conclusion.*

**Impact:** high — converted three false claims into one credible mechanism plus a new finding,
for $7.28.

**Promote-when:** a second work stream finds that raising n replaced a dead claim with a better
one. At two datapoints, promote to `eval-design` as: *"When higher n kills a claim, read what
replaced it — the crude claim usually dies into a truer one."*

**Status:** validated — the replacement claims are committed (`prompt-engineering:42c55fe`) and
the method change is in the probe.

**Index row:** | W-21 | Thickening n turned a dead claim into a better one — the mechanism came back stronger than it died | validated |
