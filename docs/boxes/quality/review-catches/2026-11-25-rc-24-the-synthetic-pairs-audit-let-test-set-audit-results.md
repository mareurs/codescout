---
kind: entry
status: promoted
title: 'RC-24: The synthetic-pairs audit let test-set audit results decide what enters training'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-24
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** The synthetic-pairs audit let test-set audit results decide what enters training
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/held-out-protected-by-name.md (2026-09-28, not in git)

### RC-24 — The synthetic-pairs audit let test-set audit results decide what enters training

**Missed:** the audits were sampled by (generator, rule) without separating training pairs from T-syn pairs, and drops applied to both.
**Found by:** reading the audit and admission clauses against the rule that test sets are read last.
**Lesson:** split audit populations by generator, split and rule. Only training-side audits may decide training admission.
