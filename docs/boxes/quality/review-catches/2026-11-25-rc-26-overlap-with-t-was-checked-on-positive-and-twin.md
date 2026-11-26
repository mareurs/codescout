---
kind: entry
status: promoted
title: 'RC-26: Overlap with T was checked on positive and twin sentences only, missing overlaps through the contexts'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-26
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** Overlap with T was checked on positive and twin sentences only, missing overlaps through the contexts
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/new-vs-new-overlap.md (extended 2026-09-28, not in git)

### RC-26 — Overlap with T was checked on positive and twin sentences only, missing overlaps through the contexts

**Missed:** 51 non-T rows overlapped T's full context, including admitted positives.
**Found by:** a shingle check over all four text fields.
**Lesson:** check overlap on every field the model actually receives.
