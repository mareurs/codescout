---
kind: entry
status: promoted
title: 'RC-10: The phase-2 scorer kept no per-row votes or provenance, and ran on any judge profile'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-10
**Author:** 571eb3d6
**Date:** 2026-09-24
**Fix:** 36ad723d (patch-id 08ded7243c59e9b0c92c78b67463e78de30eb6bd)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-review.md
**Title:** The phase-2 scorer kept no per-row votes or provenance, and ran on any judge profile
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-10 — The phase-2 scorer kept no per-row votes or provenance, and ran on any judge profile

**Missed:** per-row decisions were printed as totals and never saved, so they could not be rebuilt without paying for the judge calls again. The scorer also lacked the clean-profile refusal.
**Found by:** reading the scorer's source.
**Lesson:** save each row's ballots and verdict before aggregating, and use one shared clean-channel check.
