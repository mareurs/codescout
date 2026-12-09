---
kind: entry
status: done
title: I made a probe the acceptance gate for a question it was not precise enough to answer
closed: 2026-08-26
created: 2026-08-26
entry_kind: friction
status_since: 2026-08-26
archived: 2026-12-01
---

## F-21 — I made a probe the acceptance gate for a question it was not precise enough to answer

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, blast-radius eval, Task 4d. Caught by the implementer, not by me.

**When:** I set a task's acceptance criterion to "`real <= p90` in ≥5 of 7 seeds, measured by
`scratchpad/seed_sweep_probe.py`".

**Expected:** that the probe and the fixture's own leak gate would agree, since both compare
a real lift against a null percentile.

**Got:** they disagreed by 0.10 on the shipped seed, in opposite directions. The tree
**passed** the fixture's internal gate (real 3.0689 strictly below its raw gate of 3.07) and
**failed** my probe (real 3.07 against p90 2.97). The implementer diagnosed why rather than
reporting a contradiction: the internal gate draws **240 samples across two schemes and
takes the conservative `min`**, while my probe drew **150 samples, one scheme, a different
draw seed**.

**Probable cause:** I built the probe to answer a different question — *"does each seed's own
p90 track its real value?"* — where it works well, because that question turns on comparing
two **spreads** (real 1.36 against p90 0.26) and a coarse instrument resolves that fine.
Then I reused it, without re-examining it, as a pass/fail gate on a **0.10 difference**. A
p90 of 150 samples is the 135th order statistic of a right-skewed distribution; it does not
resolve 0.10. Same tool, different job, and I never asked whether it was strong enough for
the second one.

An earlier instance in the same session should have warned me: my first run of that probe
used 30 draws and read the shipped seed's p90 as **3.71** against the **3.07** that 240
draws gives. I noticed *that* one because it was obviously wrong, and drew no general lesson
from it.

**Severity:** med — no wrong artefact shipped, and the error was conservative (it made the
gate stricter than the real one, so it could only cause extra work, never a false pass). But
it cost a task's acceptance verdict, and had it run the other way — a weak probe reporting a
pass the shipping guard would have failed — it would have waved a defective fixture into a
paid pilot.

**Status:** fixed-verified — replaced by `scratchpad/seed_sweep_v2.py`, which reproduces the
gate exactly: both schemes, 240 draws, `min(p90)`, truth set excluded from the pool. Its
verdict now agrees with the shipping guard by construction. It also prints an explicit
`edge` verdict for any margin under 0.10 rather than calling it — so the instrument states
its own resolution instead of leaving the reader to assume it has none.

**Fix idea / Pointer:** the general rule, and it is cheap: **before reusing a measurement
instrument as a gate, check it is at least as strong as the thing it is standing in for.**
Where a project already ships its own guard, the probe should reproduce that guard's exact
sampling rule rather than approximate it — then disagreement is a finding rather than an
artefact. And an instrument that cannot resolve a difference should say so in its output;
`seed_sweep_v2.py`'s `edge` label is what makes that automatic rather than remembered.

Same family as [[F-20]] — a controller claim that reached the work unchallenged because it
arrived as settled. There it was a false premise about form-pair carriers; here it was an
unexamined assumption that a probe was gate-grade. Both were caught by someone downstream
re-measuring rather than by me.

**Index row:** | F-21 | I made a probe the acceptance gate for a question it was not precise enough to answer | fixed-verified |
