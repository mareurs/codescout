---
kind: entry
status: promoted
title: 'RC-36: The labeller''s stop on a terminal failure waited behind earlier batches, so pending batches still started'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-36
**Author:** 571eb3d6
**Bug:** [[2026-09-26-codex-labeller-stop-ordering]]
**Cluster:** cluster/guard-narrower-than-its-name
**Date:** 2026-09-26
**Fix:** 14346eb4 (patch-id c453deb0228aff223e47e6346ee778cdcab66d6f)
**Lesson home:** buddy:testing-snow-leopard
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-labelling-preflight-review.md
**Title:** The labeller's stop on a terminal failure waited behind earlier batches, so pending batches still started
**Promoted to:** ~/.buddy/memory/testing-snow-leopard/failure-queued-behind-slow-work.md (2026-09-28, not in git)

### RC-36 — The labeller's stop on a terminal failure waited behind earlier batches, so pending batches still started

**Missed:** results were consumed in input order, so a later batch's second failure went unseen behind a slow earlier one. The existing tests covered per-call retry, not this path.
**Found by:** a fake-model run with batch 0 blocked and batch 1 failing twice: all 21 batches started.
**Lesson:** test the controller path where a later failure sits behind an earlier slow future, and bound pending work with a shared stop signal.
