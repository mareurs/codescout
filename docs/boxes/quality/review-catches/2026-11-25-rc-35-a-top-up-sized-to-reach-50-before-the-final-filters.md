---
kind: entry
status: promoted
title: 'RC-35: A top-up sized to reach 50 before the final filters could still fall short after the freeze'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-35
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 1249d6c5 (patch-id be40fa5fba4dc8676a3d22b622d8b260d500d4ca)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-synthetic-results-review.md
**Title:** A top-up sized to reach 50 before the final filters could still fall short after the freeze
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Compare arms only on the surface they share

### RC-35 — A top-up sized to reach 50 before the final filters could still fall short after the freeze

**Missed:** sizing from pre-freeze counts ignores how many items survive every later filter.
**Found by:** reading the stop rule against the pre-freeze counts.
**Lesson:** size a top-up from what survives every later filter.
