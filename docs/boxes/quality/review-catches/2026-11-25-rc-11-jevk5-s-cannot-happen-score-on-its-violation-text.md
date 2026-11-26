---
kind: entry
status: promoted
title: 'RC-11: JevK5''s cannot_happen score on its violation text exactly ties clean-1, so no threshold separates them'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-11
**Author:** 571eb3d6
**Date:** 2026-09-24
**Fix:** 9c0d2505 (patch-id bea0d8a8d3b6c99b32c922948f380347f751a69c)
**Lesson home:** memory:eval-design
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-review.md
**Title:** JevK5's cannot_happen score on its violation text exactly ties clean-1, so no threshold separates them
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A threshold decision is only as sound as the numbers it compares

### RC-11 — JevK5's cannot_happen score on its violation text exactly ties clean-1, so no threshold separates them

**Missed:** the positive was counted among the texts scoring above their rule's clean maximum, though it tied clean-1 exactly (0.600599).
**Found by:** rebuilding the L0 probabilities in the gate's logged order.
**Lesson:** a positive that ties a clean text cannot be separated by any threshold on that rule.
