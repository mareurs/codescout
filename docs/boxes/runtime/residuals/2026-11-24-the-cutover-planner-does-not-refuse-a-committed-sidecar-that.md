---
kind: entry
status: wontfix
title: The cutover planner does not refuse a committed sidecar that names another existing document, because it has no file system to check the owner
closed: 2026-11-27
created: 2026-11-24
direction: collections
entry_kind: residual
log:
- '2026-11-24 open created codescout:ff325b62-5287-4318-9995-60cd55853f6a'
- '2026-11-27 open -> wontfix codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: docs/boxes/quality/bugs/2026-11-22-rel-path-for-is-not-injective-so-two-documents-can-share-one.md; fixes 2b7142bb4 and a2f6a3d27
status_since: 2026-11-27
---

**What is open.** `doctor(export_augmentations)` refuses a sidecar on disk whose `owner` names another document that still exists (`refuse_foreign_owner`). The cutover planner does not. `plan_shape` in `src/librarian/cutover/sidecars.rs` reads the committed sidecar text, compares its shape with the row (`drifting_fields`) and ignores `owner`. A committed sidecar that names document B, found at the path derived for document A, is compared and taken as A's.

**Where it came from.** The `rel_path_for` mapping is not injective (the bug in the source field). The `owner` field closed the case for the doctor export (a2f6a3d27) and gave the planner a way to record it (2b7142bb4). The refusal was left out of the planner on purpose: it is a pure function over `HEAD` text and cannot ask whether the owner still exists, and a moved document must not be refused.

**What would close it.** The planner gets the set of document paths in `HEAD` (it already holds `Head.files`) and refuses a committed sidecar when its `owner` is in that set and is not `doc_rel`. A test needs an owner that exists, an owner that is gone and an owner that is missing. Decide first whether the planner should refuse at all, or report drift as it does for other fields.

**Not known.** Whether any repository holds a committed sidecar with a foreign owner. Sidecars written before the field have none, and only an export since a2f6a3d27 writes it.

## Closed

2026-11-27, wontfix for now. The planner is as the entry says: `plan_shape` (`src/librarian/cutover/sidecars.rs:36`) parses a committed sidecar and checks drift, and never reads `owner`; only `doctor.rs` calls `refuse_foreign_owner`. The entry could not say whether any repo holds a sidecar that names another existing document. Measured: the five `docs/augmentations` directories under `~/work` hold 20 sidecars (codescout 16, claude-plugins-effort-steering-s5 2, claude-plugins-regroup-experiment 1, mirela/backend-kotlin 1, claude-plugins 0), and none has an `owner:` line, so no case exists to refuse or report. The choice between refusing a foreign owner and reporting it as drift is open but has no input. Reopen it when a committed sidecar with `owner` appears. Blind spot: this reads one machine, and a clone elsewhere may hold one.
