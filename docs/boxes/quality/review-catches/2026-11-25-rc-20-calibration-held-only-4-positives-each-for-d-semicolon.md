---
kind: entry
status: promoted
title: 'RC-20: Calibration held only 4 positives each for d_semicolon and member_vs_population, so their thresholds are'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-20
**Author:** 571eb3d6
**Date:** 2026-09-25
**Lesson home:** memory:eval-design
**Outcome:** accepted-no-change
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-stage2-freeze-review.md
**Title:** Calibration held only 4 positives each for d_semicolon and member_vs_population, so their thresholds are fragile
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Freeze the whole decision rule, per comparator, before any data

### RC-20 — Calibration held only 4 positives each for d_semicolon and member_vs_population, so their thresholds are fragile

**Missed:** the freeze did not flag it.
**Outcome:** accepted, no change. Removals at 4 positives are reported as the small-sample case.
**Lesson:** report the denominator behind any per-rule threshold fitted on a handful of positives.
