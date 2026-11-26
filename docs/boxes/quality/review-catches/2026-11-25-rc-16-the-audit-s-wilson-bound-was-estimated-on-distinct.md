---
kind: entry
status: promoted
title: 'RC-16: The audit''s Wilson bound was estimated on distinct keys, while training consumes every admitted instance'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-16
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 02511d99 (patch-id ab577faceaf8c6f9aad80ba35a6bcadeb2ef6d92)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-phase1b-draft-review.md
**Title:** The audit's Wilson bound was estimated on distinct keys, while training consumes every admitted instance
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/label-unit-matches-model-input.md (2026-09-28, not in git)

### RC-16 — The audit's Wilson bound was estimated on distinct keys, while training consumes every admitted instance

**Missed:** a bound over keys is not a bound over the instance-weighted population that the loss averages over.
**Found by:** the key-multiplicity distribution from the same census.
**Lesson:** state which population a bound covers, and sample the population the loss averages over.
