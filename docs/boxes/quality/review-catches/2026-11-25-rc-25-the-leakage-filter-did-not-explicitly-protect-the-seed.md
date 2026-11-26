---
kind: entry
status: promoted
title: 'RC-25: The leakage filter did not explicitly protect the seed set S, T-syn-in or T-syn-cross'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-25
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** The leakage filter did not explicitly protect the seed set S, T-syn-in or T-syn-cross
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/held-out-protected-by-name.md (2026-09-28, not in git)

### RC-25 — The leakage filter did not explicitly protect the seed set S, T-syn-in or T-syn-cross

**Missed:** those sets were not named in the filter, and the inherited "move the smaller group" rule did not forbid moving held-out groups into training.
**Found by:** reading the filter clauses.
**Lesson:** protect every held-out set by name, and resolve a collision by dropping the training-side item, never by moving test data.
