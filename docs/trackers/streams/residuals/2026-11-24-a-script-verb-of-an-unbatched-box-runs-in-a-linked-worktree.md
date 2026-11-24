---
kind: entry
status: open
title: A script verb of an unbatched box runs in a linked worktree whose write gate is closed; the derived-only decision removes the gate and the case with it
created: 2026-11-24
direction: box
entry_kind: residual
log:
- '2026-11-24 open created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
source: batched boxes in a linked worktree, minor M-3
status_since: 2026-11-24
---

**What is open:** run_verb.rs checks the worktree write gate for a batched box only; a verb of an unbatched box runs in a closed-gate worktree and may write entry files that the next call cannot reach. A blanket refusal would also block read-only verbs (repoint dry run, and probably measure, file-provenance, inspect-observations), and codescout cannot tell the two kinds apart before the verb runs.

**Decision (operator, 2026-11-24):** work on the derived db only, no backward compatibility. With no closed gate there is no such case, so no verb check is added.

**What closes it:** the slice that removes the write gate (derived_writes_open, the CODESCOUT_DERIVED_WRITES rollback switch and the opt-in test), then delete the unbatched-verb carve-out and its test (run_verb.rs, a_script_verb_of_a_batched_box_is_refused_in_a_worktree_whose_gate_is_closed). Related roadmap: E7 and E8 of the E6 plan (docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md R14, R21).
