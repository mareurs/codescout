---
kind: entry
status: done
title: The arms separated on a metric we already logged and never reported
closed: 2026-08-25
created: 2026-08-25
entry_kind: win
status_since: 2026-08-25
archived: 2026-12-01
---

## W-13 — The arms separated on a metric we already logged and never reported

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, after establishing in [[knowledge-log-prompt-surface-measurement-session-log:F-12]] that gate 4's F1 threshold was
unreachable. Rather than accept the tie, checked what else the round-7 facts blocks
already carried.

**Pattern:** When a headline metric ties, enumerate every field the harness already
records before concluding "no effect". Reporting is a choice made once, at
instrument-build time, and it is rarely revisited; the discriminating dimension may
already be on disk, unpaid-for.

**Counterfactual:** the round-7 facts blocks carry `calls`, `prompt`, `output`,
`cost_usd` and the full `tool_args` sequence. `gates.py` surfaced only `cost`. On
the metric it *did* report, the two main arms **interleave**:

| arm | F1 (per run) | recall | tool calls (per run) | cost / 2 runs |
|---|---|---|---|---|
| `hidden-cs` | 0.8000, 0.8276 | **1.0000** | **49, 43** | $0.7722 |
| `hidden-native` | 0.8276, 0.8462 | 0.9584 | **12, 20** | $0.6020 |

F1 `{0.800, 0.828}` against `{0.828, 0.846}` overlap — which is exactly why gate 4
reads ΔF1 0.0231. Tool calls `{49, 43}` against `{12, 20}` **do not overlap at
all**: ~2.9×, with cost 28% higher.

**It is not a setup tax.** Tool-name census across both `hidden-cs` runs (92 calls):
41 `references`, 33 `symbols`, 13 `grep`, 3 `tree`, 2 `ToolSearch` — schema loading
and orientation are 5 of 92. Both `hidden-native` runs (32 calls): 23 `Bash`,
9 `Read`. The difference is behavioural: **codescout's tools induce per-symbol graph
walking; the shell induces batch sweeps.**

**Read it charitably — it is a characterisation, not a verdict.** `hidden-cs` spent
2.9× the calls and 28% more money and got the one truth site `hidden-native` missed
(recall 1.0000 vs 0.9584). Exhaustive versus fast-approximate is a real and useful
description of the two toolchains, and it is the first substantive thing this eval
has produced.

**Limits, stated because n is small:** n=2 per arm. The call-count ranges are
disjoint and the ratio is large relative to spread, but two runs cannot establish a
distribution. The recall difference is a single site in a single run. And by the
operator's own stated preference the call cost may not matter at all —
`WA:213`: *"I do not care if you take longer to come back to me with answers. I
would rather have correct answers and findings than inaccurate and fast answers."*

**Impact:** med — it does not rescue the eval's design (see [[knowledge-log-prompt-surface-measurement-session-log:W-12]]), but it converts a
"no effect" reading into a measured behavioural difference at zero additional spend,
and it is the change that made `gates.py` report calls.

**Promote-when:** a second eval in this repo ties on its headline metric while a
logged-but-unreported field separates. At two datapoints, promote to `eval-design`
as "enumerate the recorded fields before accepting a null".

**REPLICATED AT n=4, WITH A SMALLER EFFECT (round 8, 2026-08-25).** Round 8 ran the
same two arms under the new UNCERTAIN contract ([[knowledge-log-prompt-surface-measurement-session-log:F-14]]), so f1 is not comparable across
rounds -- but the call counts are the same measurement either way, and the DIRECTION
held while the MAGNITUDE did not:

| round | cs calls | native calls | ratio of means |
|---|---|---|---|
| 7 | 49, 43 | 12, 20 | 2.9x |
| 8 | 54, 33 | 31, 27 | 1.5x |

Pooled across both rounds the ranges are still disjoint -- cs [33, 54] against native
[12, 31] -- but by **two calls**, not the clean gap the n=2 reading suggested. Ratio of
pooled means 44.75 / 22.5 = 1.99x. Native's call count roughly doubled between rounds,
which the longer prompt plausibly explains and which no measurement here isolates.

The honest statement is now: cs uses more tool calls than native for the same score, in
both rounds, at a ratio somewhere between 1.5x and 2.9x. Not: 2.9x.

**Status:** validated

**Index row:** | W-13 | The arms separated on a metric we already logged and never reported | validated |
