---
kind: entry
status: done
title: Reading the real dependency chain before writing the spec turned an unbuildable trap into a buildable one
closed: 2026-08-25
created: 2026-08-25
entry_kind: win
status_since: 2026-08-25
archived: 2026-12-01
---

## W-14 — Reading the real dependency chain before writing the spec turned an unbuildable trap into a buildable one

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, immediately before writing
`docs/superpowers/specs/2026-08-25-unanchored-blast-radius-eval-design.md`.

**Pattern:** When a spec's central mechanism rests on a code structure, read the
structure in the same session, before the spec — not the design conversation's memory
of it. A design can be internally coherent and rest on a graph that does not exist.

**Counterfactual — the spec would have specified an unbuildable trap.** I had asserted,
in two consecutive messages, that `duty_multiplier` has **four** dependents, and had
designed the trap as *"two fixes exist, one of them edits the shared function."* The
bug was to sit **downstream**, in `apply_levy`. Reading `gen_fixture.py:1344-1358`
before writing showed both halves were wrong:

- `duty_multiplier` has **two** direct consumers (`LEVY_MULTIPLIER` and
  `describe_duty`), not four. The four I had quoted were callers of *different* band-C
  functions — a real number about the wrong subject, the [[knowledge-log-prompt-surface-measurement-session-log:W-10]] shape again.
- `apply_levy` is `return amount * LEVY_MULTIPLIER`. There is nothing upstream of it to
  fix, so *"two fixes, one shared"* has no second fix. The trap could not fire.

The repair was structural, not numeric: **put the defect INSIDE the shared function.**
Checking the dependents then stops being optional cleverness and becomes what doing the
job correctly requires — which is a strictly better design, and it was only reachable
by reading the code.

Without the scout, the spec would have shipped with a premise that has no
implementation, and Task 1 would have discovered it — after the spec had been reviewed
and a plan written on top of it.

**Confirming data points:**

1. This entry.
2. `F-12` (same session): the round-7 support was readable from logs that already
   existed; nobody looked, for seven rounds.
3. `W-10` (same stream): five instances of a real number attached to the wrong subject
   in one day.

**Impact:** high — it changed the trap's mechanism, not its wording, and it happened
before any review cost was spent on the wrong version.

**Promote-when:** a second spec in this repo is corrected by a pre-write scout of the
structure it rests on. At two datapoints, promote to the reconnaissance skill as
"before writing a spec, read every structure the spec's mechanism depends on."

**Status:** validated

**Index row:** | W-14 | Reading the real dependency chain before writing the spec turned an unbuildable trap into a buildable one | validated |
