---
kind: entry
status: dropped
title: 'Test-Design Discipline: The mechanical backstop'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

These three are semantic (a green suite hides them), so the durable catch is
`cargo mutants --in-diff <range>` scoped to the diff at the pre-ship boundary — the only
mechanism that flags a test reaching code without discriminating it. See `docs/RELEASE.md`
Standard Ship Sequence.

### Corollary: a surviving mutant is a hypothesis, not a finding — prove it with a throwaway probe

`cargo mutants` (or a hand-applied mutation) tells you a mutant **survived**. It does not tell
you *why*, and the two causes need opposite responses:

- **a real coverage gap** — the behaviour differs and nothing observes it, or
- **an equivalent mutant** — the behaviour does not differ at all, so no test can ever catch it.

Reporting the second as the first sends someone hunting for a test that cannot exist. Dismissing
the first as the second ships the gap. Reading the code harder does not separate them, because
the whole reason the mutant survived is that the difference is not where anyone was looking.

**The probe:** write a throwaway test that would only pass if the behavioural difference is real.
Run it against HEAD — it must **pass**. Apply the mutation — it must **fail**. Then delete the
probe and report either the demonstrated gap (handing over the probe as the fix) or the
equivalent mutant with the argument for why no observable difference exists. If you cannot
construct a probe that separates the two states, that is itself the answer.

Measured 2026-08-19, guide-ledger Phase C Task 3. Nine mutations, eight killed. The survivor
swapped the re-arm predicate's comparand from `AgentInner::default_workspace_root` to
`Agent::project_root()` — the F-52 trap, which the task brief had named in advance as "the
easiest way to get this task wrong". The full suite stayed green (33/33, 35/35, 59/59), which
proves only that nothing looked. The reviewer then wrote a probe that focus-switched to a
sub-project and re-activated the repo root by full path: **passed on HEAD, failed under the
mutation**, while every shipped test stayed green throughout. That converted "a mutation
survived" into "here is the behaviour nothing observes, and here is the test that observes it" —
and it arrived with the fix already written and verified in both directions.

Two things the same episode showed about *which* mutants deserve a probe:

- **The dangerous survivors are the self-inflicting ones.** `ctx.agent.project_root()` is the
  more obvious-looking call, so a future refactor reaches for it naturally; the failure is a
  spurious re-arm on every root re-activation while a sub-project is focused — silent, and
  exactly the waste the change existed to remove. A survivor whose mutation is *more* idiomatic
  than the shipped code is worth a probe before anything else.
- **Verify the mutation is on disk before believing the result.** Earlier in the same phase an
  edit silently failed to land and the suite reported GREEN — indistinguishable from a real
  coverage gap, and it points at writing a test for a gap that does not exist. `grep` a marker
  inside the mutated region before running. A mutation you did not verify landed is not a
  mutation you ran.

Related: `docs/trackers/archive/bug-fix-session-log.md` W-48 — the same phase's finding that a review
strong enough to leave zero surviving mutants in the *code* still under-counted a
documentation-defect class by 55%, because mutation testing has no mutant for "this comment's
stated reason is now false."


### Corollary: "compile-error → green" is the trigger for spending a mutation

A test whose only observed RED was a **compile error** has never run its assertions against a
wrong world. It went from "does not build" to "passes", and nothing in between demonstrated
that it can fail for a behavioural reason. In a statically typed language that is the *normal*
TDD cycle, so this shape is common rather than exotic — which is why it needs a trigger rather
than an instinct.

**Rule: if a new test never showed a red you can attribute to behaviour, break the thing it
claims to guard and watch it fail.** One mutation, once, before you call it evidence. Then read
**which assertion fired**, not only that one did: arms that fire apart are two properties, and two
assertions that always fire together are one.

Measured 2026-08-29 (`bug-fix-session-log:W-73`). `guard_stale_binary`'s wiring test would have
shipped looking like proof: the policy unit tests (`Some(true)` refuses, `Some(false)`/`None`
do not) all pass when the guard is written, tested, and **never called** — five green tests,
the defect 100% present, and nothing else in 4642 tests notices. Mutating the call site to
`let _ = …` failed with the exact symptom its doc comment predicted. A second instance the same
afternoon in `read_file.rs`: two pre-existing tests assert the identical property and stay green
because their 1200-short-line fixture can never reach the valve.

Two more on 2026-08-30, both whole cohorts. BL-48 shipped 8 tests, every one compile-error →
green; three mutations killed three of them (`status: fm.status` → `row.status` → `left: "open"`,
the bug's own symptom; removing the `frontmatter_changed` gate; removing the call). BL-60 shipped
8 the same way; three mutations, three kills — including one worth keeping past its bug, a
**characterization guard** proving a ~60-line function extraction was behaviour-*preserving*
rather than merely compiling. Nothing else in 4819 tests would have caught a field silently lost
in that move.

### Corollary: a passing unit test proves the function, never its reach — mutate the CALLER

Testing a function in isolation establishes that the function is correct. It says nothing about
whether anything calls it, and no amount of isolated coverage can. The two are different claims
and only a mutation *at the call site* separates them.

Found twice independently on 2026-08-30, by two sessions, each by running the mutation rather
than reasoning about coverage:

- A hook chain with four links — `edit_markdown` calls the hook, the slot holds it, the syncer
  updates the row, and an installer wires the syncer into the server (both were deleted with the old write side; the lesson stands). Three were mutation-checked. Deleting the
  install line left **all 8 tests green**. Predicted, then run, then recorded as a measured
  residual rather than claimed as coverage.
- A peer's policy resolver: a pure unit test for `resolve()` plus four wire tests. Mutating
  `embed_query` to ignore the policy entirely killed the two wire tests; **the pure resolver test
  passed.** Its author had written the prediction into the helper's doc comment beforehand and
  still reports they would not have believed it without the red.

**Rule: for any policy, guard, or hook that must be *installed* or *consulted*, the load-bearing
mutation is at the call site, not in the unit.** A residual here is worth stating plainly — "this
link is covered by nothing" is a useful sentence; a coverage claim that quietly omits it is not.
An empirical check (observe the behaviour end-to-end in a live process) narrows such a residual
from "we do not know it works" to "it works and no test guards it", which is a different and
smaller debt — but it is not a regression test and should not be recorded as one.

**Part of:** [[test-design-discipline-review-lenses]]

### Closed

Archived 2026-12-14 at the operator's word; the sections EXECUTED is not TESTED and indeterminate are kept as their own entries. The examples of this section come from the old catalog (2026-07-17): dst_ref is no longer in src, resolve_cite_ref still is. The ideas are not written in docs/conventions or knowledge/laws under these terms (searched 2026-12-14); that docs/conventions/testing-discipline.md covers some of them in other words was estimated by term counts, not read line by line.
