---
kind: entry
status: promoted
title: 'RC-30: Both generators got the same shortcut cues, so cross-generator success could not show rule learning'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-30
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** Both generators got the same shortcut cues, so cross-generator success could not show rule learning
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/a-pass-bounds-only-what-could-fail-it.md (2026-09-28, not in git)

### RC-30 — Both generators got the same shortcut cues, so cross-generator success could not show rule learning

**Missed:** one construction recipe was shared by both generators, yet cross-generator performance was claimed to show rule learning.
**Found by:** reading the prompt against the claim.
**Lesson:** transfer between generators that follow the same recipe shows transfer under that recipe.
