---
kind: entry
status: done
title: 'BL-17: reconcile a bug that sits in archive/ while still marked status: open'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-17
**Task:** Reconcile a bug that sits in archive/ while still marked status: open
**Status:** done
**Phase:** 4
**Next:** Done — defect MEASURED AS ZERO, and its own bug file is gone. artifact(find, kind=bug, filter={and:[{abs_path:{contains:'issues/archive/'}},{status:{in:['open','investigating']}}]}) returns count 0: no archived bug carries a non-terminal status. The cited bug file (897fb0fbd6eb2546) no longer resolves and is absent from the catalog even with include_archived — deleted, not moved. The INVERSE is what exists: 8 terminal-status bugs still in docs/issues/, and every one states residual work in its ## Resume (audit-doc-refs 'two follow-ups'; edit-code-remove 'the damage is fixed, the trigger is not'; workspace-toml 'implement the doctor check'; git-bash 'to close at the root'; windows-ci 'status stays open deliberately'). That pile is intentional and self-documenting, not neglect. Standing check recorded in the queue's working practices.

### BL-17 — reconcile a bug that sits in archive/ while still marked status: open
**done** — measured 0 instances; the bug file it was filed against is itself gone.
