---
kind: entry
status: promoted
title: 'RC-8: Stage 2 labelled every other sentence a negative for every rule, and did not keep incident families in one'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-8
**Author:** 571eb3d6
**Date:** 2026-09-24
**Fix:** c061be8b (patch-id aeb4cc2d4b059afd53ade49b8c13a18553cba66a)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-review.md
**Title:** Stage 2 labelled every other sentence a negative for every rule, and did not keep incident families in one fold
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/label-unit-matches-model-input.md (2026-09-28, not in git)

### RC-8 — Stage 2 labelled every other sentence a negative for every rule, and did not keep incident families in one fold

**Missed:** a correction diff is evidence only for its own rule's positive and twin. Every other (sentence, rule) cell is unknown. Incident families could also straddle folds.
**Found by:** reading the labelling contract against what a correction diff can establish.
**Lesson:** a construction labels only what it is evidence for. Mask the rest, and keep families within one fold.
