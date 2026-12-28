---
kind: entry
status: superseded
title: Skeleton race fixed (8076cb1fe, not pushed); sccache server still has TMPDIR in my scratchpad; experiments gate red from a peer commit
closed: 2026-12-28
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-28 open -> superseded codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-28
---

Fixed and merged this round (none pushed): state_dir bug via box.save_state (d21abea27), skeleton two-call race via a wait for the ledger (8076cb1fe). Closed fixed after verifying: empty .git above TMPDIR (guard in with-slot.sh, 19902746e). Measured and left open: observer wire test not reproduced at 128 and 256 loops; references slow tail at 13.4% (landed, unverified field set).
Open, needs the operator or the peer: bug 2026-12-17-experiments-gate-is-red-the-json-root-view-no-longer (high): 42e127958 made --json skip scratch promotion, cli_box_scratch still expects it; gate fails LEAN and DEFAULT with that one test. Notice 887 posted to the repo's sessions.
Side effect of mine to undo: the sccache server (pid 3917333 when checked) started with TMPDIR=/home/marius/.cache/cc-tmp/claude-1000/s/602515707779/scratchpad/marker/tmp, the folder of my guard probe. I deleted it once, builds failed with "sccache: Failed to create temp dir", I recreated the empty folder. Do not delete that folder while the server runs; it ends after its idle timeout. Lesson: a probe that sets TMPDIR for a cargo run starts the shared sccache server with it.
Load probe lessons (loaded-run.sh, session scratchpad): run build and load in ONE with-slot call, in a worktree of your own; a peer merging into the main checkout between phases forces a rebuild under load (66 min lost).
Still open for the operator: usage.db member rows (direction), edit_stale_match >= 0.95, pre-commit advisory (cached provenance index), doctor scope=repo scans (decision C 2026-12-08), E7c-1 minors items 4-6.

**Promoted from:** scratch box of session 966ccd7c-c443-48a4-8f56-f284200a07d6, entry 2026-12-17-skeleton-race-fixed-8076cb1fe-not-pushed-sccache-server (moved by the root view of session e8ce5bac-be54-4db2-9bf8-308aa94c9c49)

## Closed

Merged into [[2026-12-28-state-dir-bug-fixed-by-box-save-state-e8510bd26-merged]], which holds the decision list and the load-probe lessons. The rest is over: 8076cb1fe is in experiments, the bug on the red gate is fixed since 2026-12-17, and the sccache server with the wrong TMPDIR (pid 3917333) no longer runs (checked 2026-12-28).
