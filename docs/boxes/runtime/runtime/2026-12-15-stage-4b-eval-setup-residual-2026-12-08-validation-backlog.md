---
kind: entry
status: open
title: 'Stage 4b eval setup: residual 2026-12-08-validation-backlog still says codescout --profile code-intel; ADR revisit says no --profile flag, use --only-tool. Which is current?'
created: 2026-12-15
entry_kind: question
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
topics:
- stage-4b
---

Checked 2026-12-15: the residual `2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box` (runtime/residuals), line 13, still compares `bare` with `codescout --profile code-inte...`. The recon entry `2026-12-06-carbon-migration-the-stage-4b-harness-its-branch-and-its` says the Stage 4b harness, its branch and its images are gone. Not checked here: the ADR revisit that the title cites. The operator decides whether the residual is rewritten or dropped.

**Promoted from:** scratch box of session a5e0a5d8-272a-495c-b0fb-f7cdc17533f8, entry 2026-12-15-stage-4b-eval-setup-residual-2026-12-08-validation-backlog
