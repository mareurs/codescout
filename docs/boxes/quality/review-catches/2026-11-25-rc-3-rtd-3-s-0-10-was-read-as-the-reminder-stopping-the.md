---
kind: entry
status: promoted
title: 'RC-3: RTD-3''s 0/10 was read as the reminder stopping the violation, though 3 of 10 forks were scored before the'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-3
**Author:** 571eb3d6
**Date:** 2026-09-24
**Fix:** 0fef5562 (patch-id 0668562a7669dcf3dac496c0d9137a5519328f0e)
**Lesson home:** memory:eval-design
**Outcome:** claim-corrected
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/evals/rule-tell-scoring-2026-09-23.md
**Title:** RTD-3's 0/10 was read as the reminder stopping the violation, though 3 of 10 forks were scored before the decision point
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A claim covers exactly the population and procedure that produced it

### RC-3 — RTD-3's 0/10 was read as the reminder stopping the violation, though 3 of 10 forks were scored before the decision point

**Missed:** the scoring document said binding the rule to the claim "stops the violation". But three of the ten 3-1b forks were scored on a first turn that comes before the decision point.
**Found by:** reading which turn each fork was scored on.
**Lesson:** a score taken before the decision point describes that turn, not what the agent writes after its tool call returns.
