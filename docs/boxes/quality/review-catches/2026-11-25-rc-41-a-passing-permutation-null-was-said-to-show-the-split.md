---
kind: entry
status: promoted
title: 'RC-41: A passing permutation null was said to show ''the split carries no link but the labels'''
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-41
**Author:** 571eb3d6
**Date:** 2026-09-26
**Fix:** 96b52f0c (patch-id ee65c6ff9f755e52e96d05b51b2db8efada7aef8)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-stage1-review.md
**Title:** A passing permutation null was said to show 'the split carries no link but the labels'
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/a-pass-bounds-only-what-could-fail-it.md (2026-09-28, not in git)

### RC-41 — A passing permutation null was said to show 'the split carries no link but the labels'

**Missed:** a near-chance shuffled run shows that this run recovered no held-out signal, not that every leakage path is absent.
**Found by:** recomputing the null run's AUC and reading the conclusion against what a null can show.
**Lesson:** a passing null is a diagnostic inside its band, not proof that the split is clean.
