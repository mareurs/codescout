---
kind: entry
status: promoted
title: 'RC-31: The mechanical construction checks did not establish sentence-level labels'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-31
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** The mechanical construction checks did not establish sentence-level labels
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/label-unit-matches-model-input.md (2026-09-28, not in git)

### RC-31 — The mechanical construction checks did not establish sentence-level labels

**Missed:** the checks did not confirm that each sentence is exactly one unit under the training segmenter, and auditors did not judge the replacement inside its paragraph.
**Found by:** reading the checks against the contradiction rule.
**Lesson:** validate generated sentences with the real segmenter, and judge replacements in their full paragraph.
