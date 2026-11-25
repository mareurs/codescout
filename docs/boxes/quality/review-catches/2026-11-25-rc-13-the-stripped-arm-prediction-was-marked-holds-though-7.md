---
kind: entry
status: promoted
title: 'RC-13: The stripped-arm prediction was marked ''Holds'', though 7/8 is below this run''s 9/10'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-13
**Author:** 571eb3d6
**Date:** 2026-09-24
**Fix:** 9c0d2505 (patch-id bea0d8a8d3b6c99b32c922948f380347f751a69c)
**Lesson home:** memory:eval-design
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-review.md
**Title:** The stripped-arm prediction was marked 'Holds', though 7/8 is below this run's 9/10
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Freeze the whole decision rule, per comparator, before any data

### RC-13 — The stripped-arm prediction was marked 'Holds', though 7/8 is below this run's 9/10

**Missed:** the prediction held against the registered 8/10 but not against this run's 9/10.
**Found by:** arithmetic on the clean-checker cells.
**Lesson:** check a "not below" prediction against each comparator separately. Cells this small establish neither equivalence nor an effect.
