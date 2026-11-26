---
kind: entry
status: promoted
title: 'RC-29: Audit size, denominator and execution were underspecified; max(10%, 8) gives 9.5 at 95 pairs'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-29
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** Audit size, denominator and execution were underspecified; max(10%, 8) gives 9.5 at 95 pairs
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Freeze the whole decision rule, per comparator, before any data

### RC-29 — Audit size, denominator and execution were underspecified; max(10%, 8) gives 9.5 at 95 pairs

**Missed:** the sample-size rule, what counts as a source, the aggregation and invalid-answer handling were all open, so the drop decision could depend on choices made after the data existed.
**Found by:** arithmetic on the registered rule.
**Lesson:** freeze the formula, the unit, the aggregation and the invalid-answer policy before any data exists.
