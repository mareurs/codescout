---
kind: entry
status: promoted
title: 'RC-55: Review advice to make lesson assignment a judge-gate pass condition would have changed the fixed go/no-go rule'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-55
**Author:** 82cff72e
**Date:** 2026-09-28
**Fix:** a0b265cf (patch-id 2013104cfec03940d4ebfb144b0535420c7b0645)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** peer session 3c5b02df (Claude, codescout-38)
**Source:** docs/superpowers/specs/2026-09-26-system1-base-rate-measurement-design.md § Amendment 7 (b)2 (R109)
**Title:** Review advice to make lesson assignment a judge-gate pass condition would have changed the fixed go/no-go rule
**Promoted to:** .codescout/memories/eval-design.md@add2718d § Freeze the whole decision rule, per comparator, before any data (validity-gate bullet)

### RC-55 — Review advice to make lesson assignment a judge-gate pass condition would have changed the fixed go/no-go rule

**Valid:** dated 2026-09-28

**Missed:** reviewing the System 1 base-rate measurement's design, I recommended that the judge gate *require* the specific lesson each RTD case serves, and said this could be added before any data "without touching the go/no-go rule". But the rule's INCONCLUSIVE clause includes "the judge fails its gate", and the gate's thresholds are fixed in the spec. So a new pass condition changes when the rule returns INCONCLUSIVE.
**Found by:** the measurement's author, writing Amendment 7 (R109). It recorded lesson-assignment agreement as REPORTED beside the gate instead (`a0b265cf`).
**Lesson:** a validity gate that can send the verdict to INCONCLUSIVE is part of the decision rule. Adding, removing or tightening one of its pass conditions after registration changes the rule, even before any data exists; report the new check beside the gate instead.
