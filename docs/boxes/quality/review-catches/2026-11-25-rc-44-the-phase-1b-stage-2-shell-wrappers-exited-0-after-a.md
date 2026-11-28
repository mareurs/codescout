---
kind: entry
status: promoted
title: 'RC-44: The Phase 1b Stage-2 shell wrappers exited 0 after a child failed'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-44
**Author:** 82cff72e
**Bug:** [[2026-09-27-codex-phase1b-shell-failures-return-success]]
**Cluster:** cluster/record-asserts-an-unchecked-completion
**Date:** 2026-09-27
**Fix:** c991f226 (patch-id f0bd8c00dafbb5ece2e7e98a445af9f9d7f9559a)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-27-codex-phase1b-stop-review.md
**Title:** The Phase 1b Stage-2 shell wrappers exited 0 after a child failed
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-44 — The Phase 1b Stage-2 shell wrappers exited 0 after a child failed

**Missed:** each wrapper ended on an `echo`, and `lanes.sh` used a bare `wait`, so a failed run reported success. No recorded child failed.
**Found by:** disposable copies of the wrappers with a fake child exiting 23.
**Lesson:** a wrapper that ends on `echo` or a bare `wait` reports success whatever its children did. Pass each child's status through.
