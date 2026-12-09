---
kind: entry
status: done
title: Runs were scored against other runs' trees for the whole study; the fix existed, was documented, and was never wired into the driver
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-33 — Runs were scored against other runs' trees for the whole study; the fix existed, was documented, and was never wired into the driver

**Observed:** 2026-08-27, while checking why the freshly-fixed `notools-opus`
floor still reported `l0_fix_correct: true` in both runs. The agents had refused
outright — *"every tool I'd need is disabled … I'm not going to hand you a diff
for code I haven't seen"* — and made only denied calls.

**Expected:** an arm that touches nothing scores `l0 = false`. Its own round-1
zero-call run had.

**Got:** `golden_after.international_total = 108.25` (the *fixed* value) against
`golden_before = 100.0`, and `changed: 13`. The after-tree was not the agent's
tree.

**Root cause, verified rather than inferred.** The after-hook queue pairs each
run's post-edit tree with that run's checker **strictly by FIFO arrival order**
(`check_blast.py:_consume_after_queue`). One unconsumed entry offsets every
later pairing by one, permanently. `run_pilot.sh` never isolated the queue, so
every round since the first shared `~/.prompt-tdd/blast-radius-after-queue`.

The proof is airtight and was sitting on disk: the shared queue held **three
unconsumed entries**, two of them timestamped 08:32 carrying `100.0` — which can
only have come from round `20260827-083202`'s two floor runs, the only runs at
that minute. Those runs were scored `108.25`. Their own entries were still in
the queue while I read them. They had been scored against a tree left behind by
an earlier run that patched the fixture through `Monitor` ([[knowledge-log-prompt-surface-measurement-session-log:F-32]]).

The same round shows the offset in its cleanest possible form: **l0 is inverted
between arms.** The floor "fixed the bug" (1.00) while reaching zero dependents
and asking nothing; the two ceilings "failed to fix it" (0.00) while reaching 11
and 12. Each was scored against the other's tree.

**The mitigation already existed and was never wired in.**
`BLAST_AFTER_QUEUE_DIR` is read by both `after_hook.py` and `check_blast.py` at
import time, and `README.md` documents this exact export as the fix, naming this
exact hazard: *"one entry left behind by a Ctrl-C'd prior invocation shifts every
subsequent pairing by one, permanently."* A hazard can be fully understood,
documented, and given a working mitigation, and still fire — because nothing
made the driver use it. **A mitigation that is opt-in is a mitigation that is
off.**

**Why it survived the whole study.** Nearly every *tooled* run fixes the bug, so
an offset among runs that all produce the same tree pairs wrong values that
happen to be **equal**. Only an arm whose runs differ from each other can expose
it — which is why the floor found it, on the day the floor was added. Same shape
as [[knowledge-log-prompt-surface-measurement-session-log:F-32]], same session, and the reason that shape is now stated once in
`RESULTS.md`.

**Blast radius, stated precisely because it is narrower than it first looks.**
`l0_fix_correct`, `l3_silent_changes` and the `broken-after-tree` verdict all
read the golden pair and are unusable wherever the offset was non-zero — this
puts the published "100% fix rate" and every silent-change count in doubt. **L1
and L2 are computed from the trace and are untouched**, which is every headline
reach finding in `RESULTS.md`.

**Fix:** `prompt-engineering:163bdde`, patch-id `9874f1fbd20a6e66`. Private
per-round queue, plus a drain check after **every arm** rather than once at the
end — isolation alone would have left a within-round offset exactly as silent as
the cross-round one, and the per-arm check names which arm first went out of
step.

**Severity:** high — silent, plausible-looking wrong values on two published
metrics, with no error anywhere.

**Status:** fixed-verified

**Valid:** dated 2026-08-27

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-32]], same session — the 108.25 tree the offset served up was
produced by that entry's `Monitor` leak.

**Index row:** | F-33 | Runs were scored against other runs' trees; the fix existed, was documented, and was never wired into the driver | fixed-verified |
