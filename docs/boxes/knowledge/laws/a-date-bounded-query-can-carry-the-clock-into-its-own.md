---
kind: entry
status: in-force
title: A date-bounded query can carry the clock into its own selector
anchors:
- docs/boxes/runtime/probes/readme.md sha256:376ad91d6a0a43ee879b145f3a633fe318b56a67560896620305fbf81f1caf1b
created: 2026-11-26
entry_kind: law
log:
- '2026-11-26 in-force created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-26 in-force confirmed codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-25
status_since: 2026-12-21
---

**A date-bounded query can carry the clock into its own SELECTOR, and [[a-confident-wrong-answer-is-often-a-real-measurement-of-an]]'s
temporal remedy is a no-op against it.** [[a-confident-wrong-answer-is-often-a-real-measurement-of-an]] covers a probe that measured an
instant which has passed, where bracketing works. This is the other direction: the
time you run the command silently defines *what the command asks*. Git's approxidate
completes fields you omit from `time(NULL)`, so `--since='2026-09-01'` does not mean
the start of that day — it means that day **at the hour you happen to run it**.
Measured 2026-09-06 at 20:45:38 local: `git rev-list --count --since='2026-09-01'`
returned **636** where `--since='2026-09-01 00:00:00'` returned **859**. 223 commits,
26% of the population, exit 0, no warning.

**Bracketing does not reach this, and neither does a positive control**, because the
command is perfectly deterministic *within an hour* — re-run it back-to-back and it
reproduces exactly, which reads as a stable instrument. Only running it at a
different time of day reveals anything, and that is the one variation nobody makes on
purpose. The tell that actually surfaced it was an **impossible ordering**: a later
cutoff returning more rows than an earlier one (`--since='2026-09-01'` → 636 against
`--since='2026-09-01 02:01:38'` → 807). Fully specify every date —
`'YYYY-MM-DD 00:00:00'` or ISO with an offset — and when publishing a date-bounded
count, state the spelling *and* the instant you ran it. A bare-date count is not
reproducible by a reader an hour later, and nothing in its output says so. Live
in-tree instances: **zero**, swept at `c9e6cb6b` (see the bug file) — the exposure is
ad-hoc measurement, which is exactly how it was found and one step from a published
wrong denominator.
(`docs/issues/archive/2026-09-06-a-bare-date-in-gits-since-is-filled-from-the-current-wall-clock.md`)

## Reaffirmed

2026-11-26: The file it is anchored at changed in the move of the probes to boxes; the rule itself is unchanged.

2026-12-21: Checked docs/boxes/runtime/probes/readme.md diff (7df9d387c, 87bd69305 only removed template-duplicate sections and aligned summaries); this measurement law is unchanged.
