---
kind: entry
status: promoted
title: 'RC-43: A temperature at its lower bound was read as proof that a head''s calibration items were perfectly separated'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-43
**Author:** 571eb3d6
**Date:** 2026-09-26
**Lesson home:** buddy:ml-training-takin
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-stage1-review.md
**Title:** A temperature at its lower bound was read as proof that a head's calibration items were perfectly separated
**Fix:** 8254d636 (patch-id da9a0d7d52a01ec03b5c936c885b714306ffba7b)
**Promoted to:** ~/.buddy/memory/ml-training-takin/diagnostic-clears-only-its-named-cause.md (2026-09-28, not in git)

### RC-43 — A temperature at its lower bound was read as proof that a head's calibration items were perfectly separated

**Missed:** hitting the bound does not prove separation in general, even though all 17 cases here were in fact separated.
**Found by:** checking all 17 cases against their calibration logits.
**Outcome:** claim-corrected, 2026-09-28, in `8254d636` (patch-id `da9a0d7d52a01ec03b5c936c885b714306ffba7b`). A dated correction beside the registered sentence rests the conclusion on the logit check rather than on the bound.
**Lesson:** a parameter on its bound does not prove the property. Check the logits directly.
