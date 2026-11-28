---
kind: entry
status: duplicate
title: 'RC-7: The local-classifier plan chose C1 on held-out T while promising T is never read during selection'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 duplicate created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-7
**Author:** 571eb3d6
**Bug:** [[2026-09-24-codex-local-selector-test-set-selection]]
**Date:** 2026-09-24
**Fix:** c061be8b (patch-id aeb4cc2d4b059afd53ade49b8c13a18553cba66a)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** duplicate
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-review.md
**Title:** The local-classifier plan chose C1 on held-out T while promising T is never read during selection
**Promoted to:** buddy data-leakage-snow-pheasant SKILL.md Operating Principle 2 (test set is touched once); cross-referenced from ~/.buddy/memory/data-leakage-snow-pheasant/held-out-protected-by-name.md

### RC-7 — The local-classifier plan chose C1 on held-out T while promising T is never read during selection

**Missed:** Stage 4 picked C1 by its T any-fire rate, spending T on selection before presenting it as the held-out evaluation.
**Found by:** reading the two conflicting sections side by side.
**Lesson:** a held-out set used to choose an arm becomes a selection set. Choose on validation, freeze the choice, then read T.
