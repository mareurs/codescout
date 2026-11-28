---
kind: entry
status: promoted
title: 'RC-19: The Stage 2 freeze asserted counts taken before segmentation, not the positive rows it wrote'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-19
**Author:** 571eb3d6
**Bug:** [[2026-09-25-codex-freeze-positive-count-guard]]
**Cluster:** cluster/value-correct-in-a-frame-its-name-does-not-state
**Date:** 2026-09-25
**Fix:** da67db02 (patch-id 99a0f1838c3548255280b22d3ed134fb018fe7e6)
**Lesson home:** buddy:testing-snow-leopard
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-stage2-freeze-review.md
**Title:** The Stage 2 freeze asserted counts taken before segmentation, not the positive rows it wrote
**Promoted to:** ~/.buddy/memory/testing-snow-leopard/assert-on-what-was-written.md (2026-09-28, not in git)

### RC-19 — The Stage 2 freeze asserted counts taken before segmentation, not the positive rows it wrote

**Missed:** `count[rule]` was incremented before `row()` could drop a target, yet it was described as a check on frozen positives. Four rules already differed.
**Found by:** a byte-identical baseline freeze, plus an in-memory mutation that dropped every positive and still passed.
**Lesson:** assert the invariant on the rows actually written, after every filter that can drop them.
