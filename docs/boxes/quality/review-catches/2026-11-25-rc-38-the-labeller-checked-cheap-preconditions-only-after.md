---
kind: entry
status: promoted
title: 'RC-38: The labeller checked cheap preconditions only after spending on the Codex call'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-38
**Author:** 571eb3d6
**Date:** 2026-09-26
**Fix:** 14346eb4 (patch-id c453deb0228aff223e47e6346ee778cdcab66d6f)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-labelling-preflight-review.md
**Title:** The labeller checked cheap preconditions only after spending on the Codex call
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-38 — The labeller checked cheap preconditions only after spending on the Codex call

**Missed:** the worker count and the Claude channel were validated only after the expensive call had been made.
**Found by:** integration tests run against the pre-fix runner.
**Lesson:** check cheap preconditions before creating outputs or spending.
