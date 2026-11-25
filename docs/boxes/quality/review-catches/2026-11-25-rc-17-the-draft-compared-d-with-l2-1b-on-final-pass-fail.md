---
kind: entry
status: promoted
title: 'RC-17: The draft compared D with L2-1b on final pass/fail after pruning heads separately per arm'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-17
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 02511d99 (patch-id ab577faceaf8c6f9aad80ba35a6bcadeb2ef6d92)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-phase1b-draft-review.md
**Title:** The draft compared D with L2-1b on final pass/fail after pruning heads separately per arm
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Compare arms only on the surface they share

### RC-17 — The draft compared D with L2-1b on final pass/fail after pruning heads separately per arm

**Missed:** different menus alone can change a gate result, so the comparison could partly measure coverage rather than the training change.
**Found by:** reading Step 4's pruning rule against the causal comparison.
**Lesson:** read a causal comparison on the heads both arms keep. This became the common menu.
