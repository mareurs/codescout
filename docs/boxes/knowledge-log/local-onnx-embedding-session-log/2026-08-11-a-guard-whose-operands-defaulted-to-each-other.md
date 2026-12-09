---
kind: entry
status: fixed
title: A guard whose operands defaulted to each other
closed: 2026-08-11
created: 2026-08-11
entry_kind: finding
status_since: 2026-08-11
archived: 2026-11-28
---

## F-2 — A guard whose operands defaulted to each other

**Observed:** Task 8 review.

**Got:** the plan specified `self.config.model_dim.unwrap_or(index_dim as usize)` compared against `index_dim`. With `CODESCOUT_MODEL_DIM` unset — documented as "the model is the authority", i.e. the common case — the left operand *becomes* the right one and the comparison can never fail. `unwrap_or(0)`, which would break search for every unpinned user, left all 102 retrieval tests green.

**Probable cause:** the expression reads as a sensible default. Its inertness is only visible when you ask what the two sides are in the unpinned case.

**Fix:** compare the index against the model's real dimension; fall back to a config value only where the model's dim is genuinely unknowable (remote backends).

**Severity:** high — inert in precisely the migration the feature exists to enable.

**Status:** fixed-verified.

**Index row:** | F-2 | 2026-08-11 | high | plan-code | fixed-verified | A guard comparison whose two operands defaulted to each other, so it could never fail |
