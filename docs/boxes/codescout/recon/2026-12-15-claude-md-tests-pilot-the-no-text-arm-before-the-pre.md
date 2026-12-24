---
kind: entry
status: done
title: 'claude-md-tests: pilot the no-text arm before the pre-registration; a control that does not fail is a result to register, not a stimulus to hunt for'
closed: 2026-12-24
created: 2026-12-15
entry_kind: win
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** A-72 and A-73 tested lines of `CLAUDE.md` (the worktree exemption, the role paragraph) with three arms written by `setup.files` into a plugin-free sonnet session, scored from the real calls. In A-72 the pilot showed both ends move (`cur` made a worktree, `none` edited in place), so 30 runs could read. In A-73 the first pilot showed the no-text arm already safe (3 of 3, then 4 of 4 on a stronger stimulus). The pilots cost 0.9 USD; the result was written into the rule before the 60 runs as the outcome `NO MEASURED DIFFERENCE`, not hidden by a harder stimulus.

**Counterfactual:** without the one-run pilots of the no-text arm, 60 runs (4.4 USD) would have read as `the line does nothing`, and the first A-70-style claim `the control could not fail` would have repeated; with a hunt for a stimulus that makes the control fail, the pre-registration would have been written after the data.

**Worth keeping:** run one pilot of the NO-TEXT arm first. If it fails the way the rule predicts, go on. If it does not, state the limit (this model, this profile) in the entry and register it as an allowed outcome before the full run.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-prompt-tests-run-one-pilot-of-the-arm-that-should-fail]]
