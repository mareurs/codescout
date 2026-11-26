---
kind: entry
status: promoted
title: 'RC-42: ''The loss only fell from there'' went beyond the logging resolution of running means every 200 rows'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-42
**Author:** 571eb3d6
**Date:** 2026-09-26
**Fix:** 96b52f0c (patch-id ee65c6ff9f755e52e96d05b51b2db8efada7aef8)
**Lesson home:** memory:eval-design
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-stage1-review.md
**Title:** 'The loss only fell from there' went beyond the logging resolution of running means every 200 rows
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A claim covers exactly the population and procedure that produced it

### RC-42 — 'The loss only fell from there' went beyond the logging resolution of running means every 200 rows

**Missed:** the maximum was taken over running means logged at intervals, not over every step.
**Found by:** reading the logging frequency against the claim.
**Lesson:** a maximum over logged means is an observation at that interval only.
