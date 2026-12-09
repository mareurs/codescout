---
kind: entry
status: done
title: gates.py reported means only, hiding a three-valued instrument for seven rounds
closed: 2026-08-25
created: 2026-08-25
entry_kind: friction
status_since: 2026-08-25
archived: 2026-12-01
---

## F-12 — gates.py reported means only, hiding a three-valued instrument for seven rounds

**Valid:** conditional — gates.py prints per-run value sets and a range check

**Observed:** 2026-08-25, re-reading the round-7 pilot logs for *range* rather than
*validity*.

**When:** After seven rounds of fixture work and $8.28, while asking why gate 4
would not separate.

**Expected:** F1 is a continuous measure; a 0.10 threshold is a reasonable bar that
more runs could clear.

**Got (measured):** across **all 12 round-7 runs** there are exactly **three**
distinct outcomes — `f1 0.8000 / P 0.6667 / R 1.0` (7 runs, 12 truths + 6 extras),
`0.8276 / 0.7059 / 1.0` (4 runs, 12 + 5), `0.8462 / 0.7857 / 0.9167` (1 run,
11 + 3). Total observed F1 range **0.046**. Since every per-run value lies in
[0.8000, 0.8462], any two arm means lie there too, so `|Δmean| ≤ 0.046` — **gate 4's
`ΔF1 ≥ 0.10` is unreachable by construction**, at any sample size, while runs land
in this value set. The instrument's resolution is one borderline symbol; its full
dynamic range is about three.

**Probable cause:** `gates.py::summarise` computes plain means for f1 / recall /
precision / bands and reports no dispersion — no min/max, no std, no distinct-value
count. A three-valued output is invisible in a table of means. Worse, the diversity
check we *did* have pointed the other way: round 7 reported **12 distinct answers**,
which reads as healthy variance. Twelve distinct answers collapsed onto three
distinct scores; the metric was measuring the wrong layer.

**Severity:** high — it is the direct cause of seven rounds spent tuning a fixture
whose gate could not be reached, and it would have licensed the $40.14 phase-2 run.

**Fix:** `gates.py` now prints per-arm **tool calls** and the **per-run value set**
alongside the mean, and gate 4 reports the observed range so an unreachable
threshold is visible in the same table that evaluates it.

**Generalisation (the reusable half):** a pilot has two jobs and we assigned it one.
*Is the number real* (validity) and *can the number move* (range) are independent
questions. Range is the cheaper one — it needs no ground truth, only the spread of
what came back — and checking it first would have preceded the leak-guard sweep, the
null control and the mutation harness, all of which were built on top.

**Status:** fixed-verified

**Index row:** | F-12 | gates.py reported means only, hiding a three-valued instrument for seven rounds | fixed-verified |
