---
kind: entry
status: inbox
title: a headless onboarding run skipped its own Phase 2 gate and Coverage Verification, and still reported itself finished
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
session: 648b7f33-a105-4903-aafc-63966f8241ed
severity: med
status_since: 2026-12-01
tool: onboarding
---

**What happened:** One headless Sonnet 5.5 run of today's onboarding prompt (binary `cfdc0d911`, synthetic Python repository of 274 files, 0.40 USD, 59 turns, 70 s) wrote all six memories and the system prompt. It did not meet the prompt's own Phase 2 gate: 0 `search_by_description` calls and 2 `grep` calls against "at least 5 concept-level queries", and 0 `call_graph` calls against "use call_graph for at least one flow". It did not read the memories back, although the Coverage Verification step says so, and it said so itself. Every question to the user was answered by default or skipped: repo name `proj` taken, embedding menu skipped, CLAUDE.md table skipped.

**What I did:** stopped before the pilot. The memories also held the planted defect of the fixture, because the only test file in it is about that code.

**Worth keeping:** n=1, one model, one repository. A checklist in the prompt is not a check: the tool could count its own calls and refuse or warn at the first memory write.
