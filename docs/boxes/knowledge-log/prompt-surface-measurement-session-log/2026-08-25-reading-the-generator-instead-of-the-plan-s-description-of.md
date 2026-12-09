---
kind: entry
status: done
title: Reading the generator instead of the plan's description of it caught three defects, one of which had no downstream gate at all
closed: 2026-08-25
created: 2026-08-25
entry_kind: win
status_since: 2026-08-25
archived: 2026-12-01
---

## W-15 — Reading the generator instead of the plan's description of it caught three defects, one of which had no downstream gate at all

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, pre-dispatch reconnaissance for Task 1 of the un-anchored
blast-radius eval plan, subagent-driven mode. Scout cost: eight `run_command` greps and
four ranged reads of `scenarios/hidden-info/gen_fixture.py` — no subagent, no dispatch.

**Pattern:** Before dispatching the first implementer of a plan that *copies and edits an
existing generator*, read the generator's own machinery — not the symbols it exports, but
its **protocols**: what order it writes things in, what it reserves, what it refuses. Grep
for every constant and CLI flag the plan tells the implementer to change, in the file the
plan names.

**Counterfactual, per finding:**

- [[F-18]] (constants + `--out`): the implementer hits `AttributeError` and an argparse
  rejection in its first two minutes. Cost without the scout ≈ one clarification
  round-trip. **A downstream gate exists.**
- [[F-16]] (leak sweep in the wrong file): the implementer of Task 2 runs
  `pytest test_fixture.py -k leak`, sees `0 selected`, exit 0, and reports the step passed.
  The task review reads a diff in which nothing about the sweep appears — because nothing
  was written. Cost without the scout: the anti-oracle guard is absent from the eval, and
  the first indication is a pilot in which one `grep getattr(` would have been the whole
  answer. **The only gate is a human noticing a zero.**
- [[F-17]] (`_planted_paths()`): **no gate at any layer.** A filler collision overwrites a
  dependent silently; the tree stays byte-stable; `DEPENDENTS` still lists six; the checker
  reads L2 from the trace and scores the missing row as "the agent never reached it" in
  *both* arms, forever. It would have surfaced as a plausible number.

**Confirming data points:**
1. This session — three findings, one ungated, before any subagent ran.
2. [[W-14]] (2026-08-25) — reading the real dependency chain before writing this same
   spec turned an unbuildable trap into a buildable one.
3. `bug-fix-session-log:W-2` / `F-3` (2026-05-18) — pre-dispatch scout caught a
   plan citing a `RecoverableError.hint` field that does not exist.

**Impact:** high — the [[knowledge-log-prompt-surface-measurement-session-log:F-17]] class is the one that matters. A defect with a downstream gate
costs a round-trip; a defect with no gate costs the validity of every number the instrument
later produces, and is discovered (if ever) long after the runs are paid for.

**Promote-when:** at a fourth datapoint, or at a second *ungated* one, promote to
`CLAUDE.md` / the reconnaissance skill as: **"Before the first dispatch of a plan that
copies an existing generator or harness, read that file's write-ordering and reservation
protocol — a plan describes the artifact, and the bugs live in the machine that produces
it."** Distinct from the existing type-shape rule (`bug-fix-session-log:W-2`), which is
about signatures; this one is about *protocols between passes*.

**Status:** validated — three findings, ruled and carried into the Task 1 dispatch before
any subagent ran.

**Index row:** | W-15 | Reading the generator instead of the plan's description of it caught three defects, one with no downstream gate at all | validated |
