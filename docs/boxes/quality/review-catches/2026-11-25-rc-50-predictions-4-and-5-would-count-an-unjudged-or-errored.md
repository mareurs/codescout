---
kind: entry
status: promoted
title: 'RC-50: Predictions 4 and 5 would count an unjudged or errored clean-12 cell as ''did not fire'''
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-50
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** Predictions 4 and 5 would count an unjudged or errored clean-12 cell as 'did not fire'
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A missing judgment is not a NO

### RC-50 — Predictions 4 and 5 would count an unjudged or errored clean-12 cell as 'did not fire'

**Missed:** a rule absent from the judged rows read as NO, which favours prediction 5.
**Found by:** reading how the summary reads `clean-12`.
**Lesson:** absence of a judgment is not a NO. Refuse to read a prediction from a cell that was not judged.
