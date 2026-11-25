---
kind: entry
status: promoted
title: 'RC-34: Admitting audits by cell would silently accept individually disputed pairs as training labels'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-34
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 1249d6c5 (patch-id be40fa5fba4dc8676a3d22b622d8b260d500d4ca)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-synthetic-results-review.md
**Title:** Admitting audits by cell would silently accept individually disputed pairs as training labels
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/label-unit-matches-model-input.md (2026-09-28, not in git)

### RC-34 — Admitting audits by cell would silently accept individually disputed pairs as training labels

**Missed:** eight pairs marked "disagree" sat in retained cells, three of them disputing the target label itself.
**Found by:** recomputing each cell's decision and locating the disputed pairs.
**Lesson:** a cell-level threshold can admit items already known to be disputed. Register an item-level decision.
