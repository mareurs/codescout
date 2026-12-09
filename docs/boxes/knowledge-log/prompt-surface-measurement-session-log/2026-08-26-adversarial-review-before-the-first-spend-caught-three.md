---
kind: entry
status: done
title: Adversarial review before the first spend caught three defects that would each have produced a fabricated pilot result
closed: 2026-08-26
created: 2026-08-26
entry_kind: win
status_since: 2026-08-26
archived: 2026-12-01
---

## W-18 — Adversarial review before the first spend caught three defects that would each have produced a fabricated pilot result

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, blast-radius eval, Tasks 6b–8, across five opus review passes.

**Pattern:** For an eval, review the **instrument** adversarially before spending on the
measurement, and require each finding to be shown by construction rather than argued. The
specific move that worked every time: **apply the mutation and look**, never read the test and
reason about it.

**Counterfactual — three defects, each of which would have produced a confident wrong number
rather than an error:**

1. **B-1 (Task 6b).** `after_hook.py` resolved `golden.py` via
   `Path(__file__).resolve().parent`, correct for the in-place script and wrong for the copy
   `install_hooks` places in a separate `hooks_dir` — it copies only `hook.source`. Every
   installed run would have scored **`broken-after-tree`, unconditionally, across all five
   arms**. A pilot would have reported 100% "the agent broke the tree" as a *number*. All 14
   tests were green because both subprocess tests ran the in-place script, and the arm test
   asserted the **declaration**, never the **installation**.
2. **F1 (Task 7).** `gates_blast.py` classified against raw verdict strings that never appear —
   `surface_lib.py:199` wraps every predicate return as `"PASS"` / `f"FAIL({cls})"` before
   `log_run` writes it. Fed a real pilot log: `n_clean = n_broken = 0`, every arm contaminated,
   **all five gates REFUSED, exit 1**. Its 39 tests were green because they validated the
   module against a format the harness never writes.
3. **N1 (Task 7 fix round).** Widening the countable set to `len(good)` let
   `FAIL(checker-error:<ExcType>)` — which `surface_lib` writes itself — count as an arm
   outcome. Constructed with ten real crashed-checker runs: **gate 3 FAIL, gate 5 FAIL**,
   printing `!! GATE 5 FAILED -- TOOL DENIAL LEAKED`, with `main()` returning 0. A crashed
   checker reported as a finding about tool denial.

Each defect was invisible to a passing suite, and each would have produced a **fabricated
result**, not a failure — the shape that gets published.

**Confirming data points:**
1. This entry — three blocking-class defects caught pre-spend, all by construction.
2. Same session, Task 5: two mutation classes survived a green suite (`_TEXT_KEYS` reduced →
   10 passed; `DEPENDENT_PATHS[:-3]` → 10 passed), and the review's *own* proposed remedy was
   inert — it iterated the constants its mutation shrank, staying GREEN while the detector had
   gone blind to `pattern`.
3. Same session, Task 8: a probe entry with `must_pass=()` gutting the detector wholesale was
   graded a clean kill, because the harness never guarded its own table's shape.

**Impact:** high — the eval's first spend is Task 9, and each of the three would have bought a
confident, wrong table. Cost of the discipline: five opus review passes and several fix rounds,
against a pilot budget of roughly $6–12.

**Promote-when:** a second work stream where adversarial pre-spend instrument review catches a
result-fabricating defect a green suite missed. Then promote to CLAUDE.md as: *"Before an eval
spends, review the instrument adversarially and require findings by construction — a green
suite is not evidence about the thing it guards."* See memory `eval-design` §§ *The
instrument/subject verdict boundary* and *A green suite is not evidence*, which already carry
the reusable half.

**Status:** validated — three datapoints in one session, all caught before any spend.

**Index row:** | W-18 | Adversarial review before the first spend caught three defects that would each have produced a fabricated pilot result | validated |
