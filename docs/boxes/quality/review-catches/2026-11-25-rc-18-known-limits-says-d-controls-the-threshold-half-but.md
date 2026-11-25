---
kind: entry
status: promoted
title: 'RC-18: Known limits says D controls the threshold half but not calibration, though Step 4 refits both for D'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-18
**Author:** 571eb3d6
**Date:** 2026-09-25
**Lesson home:** memory:eval-design
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-phase1b-draft-review.md
**Title:** Known limits says D controls the threshold half but not calibration, though Step 4 refits both for D
**Fix:** 8254d636 (patch-id da9a0d7d52a01ec03b5c936c885b714306ffba7b)
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A control isolates exactly what it varies

### RC-18 — Known limits says D controls the threshold half but not calibration, though Step 4 refits both for D

**Missed:** D goes through Step 4, which refits both temperature and threshold.
**Found by:** reading the sentence against Step 4.
**Outcome:** claim-corrected, 2026-09-28, in `8254d636` (patch-id `da9a0d7d52a01ec03b5c936c885b714306ffba7b`). A dated correction beside the registered sentence says that D controls for the combined post-training procedure and separates neither half.
**Lesson:** a control taken through a procedure that refits two things controls their combination, not one of them.
