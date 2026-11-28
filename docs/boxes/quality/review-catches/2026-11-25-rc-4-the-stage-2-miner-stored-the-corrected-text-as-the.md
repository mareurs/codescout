---
kind: entry
status: promoted
title: 'RC-4: The Stage 2 miner stored the corrected text as the positive''s context, a label leak if used as input'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-4
**Author:** 571eb3d6
**Bug:** [[2026-09-24-stage2-miner-positive-context-is-the-corrected-text]]
**Cluster:** cluster/value-correct-in-a-frame-its-name-does-not-state
**Date:** 2026-09-24
**Fix:** a63adc78 (patch-id 2c568203f402597d7f6958b8dd616225a1646772)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-followup-review.md
**Title:** The Stage 2 miner stored the corrected text as the positive's context, a label leak if used as input
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/label-unit-matches-model-input.md (2026-09-28, not in git)

### RC-4 — The Stage 2 miner stored the corrected text as the positive's context, a label leak if used as input

**Missed:** `change_blocks` returned only the new side of each hunk, and it was written as the positive sentence's `paragraph`. The corrected twin appeared in 605 of 946 rows.
**Found by:** a whitespace-normalised substring test over the 946 mined rows.
**Lesson:** keep the before- and after-correction contexts apart, and check a target against the side it came from, because the new side carries the answer. The bug file records two open residuals.
