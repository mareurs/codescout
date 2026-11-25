---
kind: entry
status: promoted
title: 'RC-32: Independent filtering could break the pairing between the two generators'' test sets'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-32
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** Independent filtering could break the pairing between the two generators' test sets
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Compare arms only on the surface they share

### RC-32 — Independent filtering could break the pairing between the two generators' test sets

**Missed:** pairs were dropped independently per generator, so the two recalls could cover different seed populations.
**Found by:** reading the filtering clauses.
**Lesson:** compare generators only on seed ids that survive in both sets.
