---
kind: entry
status: dropped
title: Eval design rules 18-20 of 44 (archived)
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** Archived on the same day.

## (2 of 2) A fixture's bucket mix is an empirical claim — measure it against real corpora, don't ask

| vector | % files | sites | grep-by-name? | `references()`? | verdict |
|---|---|---|---|---|---|
| `inherit` | **48.0%** | 18,441 | usually | usually | drop — lands in BOTH_FIND |
| `callback` | **21.6%** | 14,606 | no | **wrong direction** | **a new axis, not a cell** |
| `assembled` | **9.4%** | 2,598 | **no** | **no** | **true fourth cell** |
| `registry` | **5.2%** | 4,453 | **no** | reaches the table, stops | fourth cell, other flavour |
| `monkeypatch` | 2.6% | 672 | yes | partly | drop — spells the name, and rare |
| `entrypoint` | 0.2% | 24 | `.toml` only | no | drop — config rows cover it |

**The design test is not "is this mechanism real" — all six are. It is "does it occupy a
distinct point in the tool-advantage space", because that is what the partition partitions.**
By that test the most *common* vector (`inherit`, 48%) is worthless — LSP resolves overrides
and grep finds the method name, so it is BOTH_FIND under another name. Prevalence and
discriminating power are close to uncorrelated here.

- **`assembled`** — `getattr(mod, "duty_" + kind)`. The token `duty_multiplier` exists
  *nowhere* in the dependent, so neither tool can reach it; only reading and reasoning can.
- **`registry`** — `@register("duty")` plus `REGISTRY["duty"]()`. The name exists as a
  string, but a *different* string. Strictly harder than LEXICAL_ONLY, which at least leaves
  the real name greppable.
- **`callback`** — the arrow points the other way: the defect calls the dependent. An agent
  asking *"who depends on this?"* runs callers and structurally cannot arrive, whatever tool
  it holds. Orthogonal to the 2×2 rather than a hole in it.

`Decision (2026-08-26): do NOT add any of them to this eval yet.` Two reasons, and the
second is the one that generalises. **(1) Cost:** every addition moves the generated tree,
re-deriving the leak sweep, the null-control bars — the lift ceiling is `N/n`, so changing
the truth-set size changes what is even *detectable* — and the edge-margin seed calibration.
Task 2b was exactly this change and cost a full task plus two fix rounds. **(2) A fourth cell
where neither tool can win REDUCES the eval's power.** Every dependent placed there is a
dependent that cannot express a difference between the arms. A bucket measuring *reasoning*
does not belong in an eval whose hypothesis is about *retrieval*; it is a second eval, and a
tool-independent one.

**Revisit trigger — read the pilot's traces first.** If BOTH_FIND / CHASE_REQUIRED /
LEXICAL_ONLY all saturate or all floor, the instrument is not resolving the three buckets it
already has and a fourth is premature. That read is free: it comes from data Task 9 collects
anyway. If they *do* separate, the highest-value addition is the **inverted axis**, and it
likely deserves its own fixture — it changes the question (*"who depends on this?"* →
*"what does this touch?"*), and a question change is a new eval, not a new row.

**Two more vectors named but NOT measured**, because AST shape does not find them: **value
coupling** (the dependent hardcodes the constant, so grep-by-*value* works and
grep-by-*name* does not) and **test golden files** (an expected value baked into an
assertion, naming nothing). Both are real, both are classic agent blind spots, and both need
a different detector.

## The instrument/subject verdict boundary — allow-list it, never deny-list it

Any eval that classifies run outcomes has a boundary between *the subject did something* and
*the instrument broke*. Crossing it in the dangerous direction produces a **confident finding
about the subject out of an instrument fault** — which looks like a number, not an error, and
is therefore indistinguishable from a result. It happened **three times in one task** on
blast-radius, each time surviving a green suite:

| the fault | how it scored |
|---|---|
| `BLAST_GOLDEN_AFTER_ROOT` not exported | `broken-after-tree` — *"the agent's own edit broke the tree"* |
| Stop hook could not locate `golden.py` once installed | same, **unconditionally, on every arm** |
| checker raised, caught as `FAIL(checker-error:KeyError)` | `!! GATE 5 FAILED -- TOOL DENIAL LEAKED` |

**The structural fix is an allow-list with a safe default, and the reason is not stylistic.**
The instrument-failure set is **unbounded by construction**: `surface_lib.run` writes
`FAIL(checker-error:<ExcType>)`, interpolating *any* exception type name. No deny-list can
enumerate that. So a run counts only if its verdict is in an explicit, justified set —
blast-radius's is exactly three (`PASS`, `FAIL(broken-after-tree)`, `FAIL(native-tool-used)`),
each traceable to a branch in the checker where the **arm** did something. Everything else,
including verdicts nobody anticipated, is an instrument failure and excludes the run.

Two properties make it hold:

- **Direction of default decides the failure mode.** Deny-listing counts every unforeseen
  class; allow-listing excludes it. Same information, opposite outcome — and only one fails
  toward *"we cannot tell"* rather than toward a confident wrong number.
- **Pin the set from BOTH sides.** Narrowing it must break tests (it drops real results) and
  widening it must break tests (it manufactures fake ones). A one-directional mutation proves
  half a set. Measured: narrowing to `PASS` alone failed 14 tests; widening to swallow
  `checker-error` failed 3.

**The generalisation:** a deny-list inherited from a sibling eval keeps its syntax and loses
its guarantee. `hidden-info`'s `"indeterminate:" not in verdict` was correct *there*, where the
instrument classes were closed. Copied into an eval whose checker can raise arbitrary
exceptions, the same predicate silently changed meaning. **When copying a classifier across
evals, re-derive what its complement contains.**

## A green suite is not evidence about the thing it guards

Three consecutive tasks shipped guards that could not fail, every one under a passing suite:

- **39/39 tests validated a module against a log format the harness never writes.**
  `surface_lib.py:199` wraps every predicate return as `"PASS"` / `f"FAIL({cls})"` before
  logging; the module classified against the raw class. Fed real logs, all five gates REFUSED
  with exit 1. The tests were real, they passed, and they measured a format nothing produces.
- A proposed remedy iterated `_PATH_KEYS + _TEXT_KEYS` to check `_PATH_KEYS + _TEXT_KEYS` —
  so the mutation shrank the test's own loop and it stayed GREEN while the detector had gone
  blind to `pattern`, the only key that sees a `grep` in **either** arm.
- A gate on detector symmetry read the L2 variant carrying a structural floor, so it passed on
  precisely the input it existed to catch.

**What separated truth from colour every time was the same move: apply the mutation and look.**
Not read the test and reason about it. The reusable rules:

- **Never let a guard iterate the thing it guards.** Pin literals (`_ALL_DETECTOR_KEYS`), so a
  shrunken constant shows up as a diff instead of a smaller loop.
- **A fix's own verification must exercise the deployed artifact, not the authored one.** The
  hook worked in place and failed as installed, because every test ran the in-place script;
  `install_hooks` copies only `hook.source`.
- **A mutation harness needs a null control**, or "the mutation was caught" is
  indistinguishable from "the copied tree does not run at all" — the same shape as a checker
  missing its exec bit reporting a clean `0/N`.
- **A surviving mutation is a finding, not a nuisance.** It names a behaviour nothing tests.

## Closed

Archived 2026-12-14 at the operator's word. Rules 1 to 36 of the topic eval-design (August 2026, from the hidden-information and setup A/B campaigns). Checked on 2026-12-14: only 5 of the 36 titles are quoted anywhere else, each by one historical document; rules 38 to 44, which are kept, are quoted by 34 entries of quality/review-catches. Whether an author applies these rules without quoting them is not known. The history of each lesson is in knowledge-log/prompt-surface-measurement-session-log. Rule 18 holds a measurement (6 dependency mechanisms over 8 corpora, 2026-08-26) whose script is in quality/probes.
