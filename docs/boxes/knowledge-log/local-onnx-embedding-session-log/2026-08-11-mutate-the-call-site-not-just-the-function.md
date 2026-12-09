---
kind: entry
status: validated
title: Mutate the call site, not just the function
closed: 2026-08-11
created: 2026-08-11
entry_kind: win
status_since: 2026-08-11
archived: 2026-11-28
---

## W-2 — Mutate the call site, not just the function

**Pattern:** a guard's unit test proves the guard works. It does not prove the code path calls it. Delete each call site in turn and confirm a *named* test dies.

**Counterfactual:** without it, three separate things on this branch were deletable with a green suite — `guarded_api_key`'s invocation (a credential leak), `guard_sparse`'s invocation, and the entire project-config read that Task 6 exists to add (3647 tests still passing).

**Impact:** high. Promoted into every brief from Task 5 onward. **Status:** validated.

**Index row:** | W-2 | 2026-08-11 | high | Make call-site mutation a standing brief requirement, not just function-level mutation | Two guards and one whole feature-config read were deletable with the full suite green | validated |
