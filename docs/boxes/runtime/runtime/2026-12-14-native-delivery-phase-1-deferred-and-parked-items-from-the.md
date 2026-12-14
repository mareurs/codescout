---
kind: entry
status: open
title: 'native-delivery phase 1: deferred and parked items from the SDD run'
created: 2026-12-14
entry_kind: note
log:
- '2026-12-14 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-14
topics:
- native-delivery
---

Phase 1 of native-tools-deliver-the-box is merged (codescout experiments 7af584480, companion main 5b657711). These items were deferred or parked during its SDD run and live nowhere else. Source: the ledger lines 121, 124-126 of the plan's progress.md, copied as written. Also open: the full `rearm` fix (have the anchored ledger record its cause), decided by the operator; the `gc()` scan-cost bug entry; the Stage 4b note.

Final review triage LATER list (kept for the final message): T1 dedup test (done in 1b); T2 unlockable-dir test sharpness, cascade prefix literal/`door-` family, `.json.lock` never removed, `let _ = lock_sidecar` unpinned; T3 bypass gate cannot see chokepoint, dropped-future window; T4 `rel` None stores absolute path, stray .git fixture, probe_tool_surface scope line, usage.db readers with no door filter; T5 one process per allowed native Read incl. images (cost decision), analyze-usage SKILL.md:18 omits Glob; T6 BENCH_REPO not refused, REAL_DB default, binary identified by mtime, trap vs SIGKILL; T1b two sequential pools; Minor 7: the door's own `attach_door_teach` (cli/call.rs:524-577) is a second partial anchor-teach on the `door-<session>` ledger (matters more when `doc` moves to the door).

Final fix wave re-review (Opus): all of A, B1, B2, C1-C3, D, E, F1-F3 ADDRESSED; no Critical/Important breakage; 2 Minor text inaccuracies, parked (no second fix wave).

  Parked: 2026-09-02 spec ~line 308 says a path key "is stamped only by `path_delivery` in the principal's anchored ledger"; an anonymous client's path keys are stamped by `call_content` in its in-memory guide ledger (types.rs:2043; path_delivery.rs:91-93 says so); notice keys (`refusal-predicate:`, server.rs:2600) and the `box-`/`door-` sibling ledgers were already stamped outside the coordinator before this branch. Ruling: text-only, true for the keyed principal; the operator may amend when merging. Cost if wrong: a reader of the 2026-09-02 spec believes an anonymous client uses the anchored ledger.

  Parked: tests/cli_box.rs:9091-9094 mutation comment claims "(or after skeleton::ensure)" would also fail the test; it would not (`ensure` does nothing for an `at` call); only the "after pending::sweep" variant is killed. Ruling: comment-only. Cost: none beyond a misleading comment.
