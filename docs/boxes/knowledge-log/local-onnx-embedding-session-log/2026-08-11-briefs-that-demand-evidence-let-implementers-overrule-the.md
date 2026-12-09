---
kind: entry
status: validated
title: Briefs that demand evidence let implementers overrule the controller
closed: 2026-08-11
created: 2026-08-11
entry_kind: win
status_since: 2026-08-11
archived: 2026-11-28
---

## W-4 — Briefs that demand evidence let implementers overrule the controller

**Pattern:** require mutation evidence and pasted output rather than assurance, and state that a measurement beats an instruction. Then implementers correct the plan instead of transcribing it.

**Counterfactual:** six plan defects were caught this way — a banned test pattern, an inert guard comparison, a false `strip_prefix` rationale, a registry assertion comparing two literals, a single-fixture mutation test that could not discriminate, and a `#[test]` + `block_on` combination that panics against `spawn_blocking`. Each was caught because the brief asked for a dead mutant, not a green run. The implementer that pushed back on the single-fixture instruction traced the short-circuit by hand and was right.

**Impact:** high. **Status:** validated.

**Index row:** | W-4 | 2026-08-11 | high | Briefs that demand evidence let implementers overrule the controller | Six plan defects were caught by implementers/reviewers, each by following "mutate before claiming" rather than my instruction | validated |
