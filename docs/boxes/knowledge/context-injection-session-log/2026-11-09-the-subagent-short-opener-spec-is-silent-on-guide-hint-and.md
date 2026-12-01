---
kind: entry
status: done
title: The subagent short-opener spec is silent on `_guide_hint` and on the census marker drift guard
closed: 2026-11-09
created: 2026-11-09
entry_kind: friction
status_since: 2026-11-22
archived: 2026-12-01
---

## F-20 — The subagent short-opener spec is silent on `_guide_hint` and on the census marker drift guard

**Valid:** dated 2026-11-09
**Status:** fixed-verified — built in `24cb43ce4` (`GuideDeliveryShape::Short`, marker built in `guide_emit.rs`, census form `subagent`); the hint is pinned end to end by `a_subagent_caller_gets_the_short_block_with_the_short_shape` and `a_subagent_opener_ships_the_short_body`, proved against a `Whole`-shape mutant in `afeb9b40b`. Residual, deferred: a later explicit `get_guide` after the short opener returns a repeat note that says the guide was "already delivered once" (see bug [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]], "Shipped 2026-11-09").

**Observed:** The spec `docs/superpowers/specs/2026-11-09-subagent-bootstrap-short-variant-design.md` (commit `d16b08ec9`) names the body, the flag and the block marker for a subagent's short session opener. It is silent on two contracts that the opener path also carries:

1. `_guide_hint`. `emit_session_opener` returns `GuideDeliveryShape::Whole`, and `inject_hint` (`src/tools/core/guide_emit.rs`) turns `Whole` into "Full guide auto-injected … do not re-call get_guide". For a short body that pointer is false, and it tells the subagent the opposite of what the body says. The `Preamble` arm exists because the same lie once neutered the preamble fallback.
2. The marker drift guard. `tests/test_census_guide_deliveries.py::test_markers_match_the_emitter` asserts that every marker literal is in `guide_emit.rs`, so the new marker must be built in that file and added to that list.

A third thing is not a gap but a constraint on wording: `session_opens_with_bootstrap_from_a_non_workspace_tool` asserts the opener carries `ALWAYS VERIFY`, which measured 100% plausibility-verified as eval arm s1. The short body must carry that literal too.

**Cost if missed:** med. A subagent would get a hint that forbids the one fetch the short body recommends, and the census would never see the new form.

**Resolution (shipped):** the plan adds a `GuideDeliveryShape::Short` variant with its own `inject_hint` text, builds the block in `guide_emit.rs`, extends the drift-guard list, and pins `ALWAYS VERIFY` in a test of the short body.

**Index row:** | F-20 | 2026-11-09 | med | plan-prose | fixed-verified | The subagent short-opener spec is silent on `_guide_hint` (the Whole hint would forbid the fetch the body recommends) and on the census marker drift guard |
