---
kind: entry
status: done
title: 'Stage 4b eval setup: residual 2026-12-08-validation-backlog still says codescout --profile code-intel; ADR revisit says no --profile flag, use --only-tool. Which is current?'
closed: 2026-12-20
created: 2026-12-15
entry_kind: question
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-20 open -> done codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
status_since: 2026-12-20
topics:
- stage-4b
---

Checked 2026-12-15: the residual `2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box` (runtime/residuals), line 13, still compares `bare` with `codescout --profile code-inte...`. The recon entry `2026-12-06-carbon-migration-the-stage-4b-harness-its-branch-and-its` says the Stage 4b harness, its branch and its images are gone. Not checked here: the ADR revisit that the title cites. The operator decides whether the residual is rewritten or dropped.

**Promoted from:** scratch box of session a5e0a5d8-272a-495c-b0fb-f7cdc17533f8, entry 2026-12-15-stage-4b-eval-setup-residual-2026-12-08-validation-backlog

## Closed

Operator decision, 2026-12-20 (review terminal): --only-tool is current (src/main.rs:50; ADR 2026-12-08-v2-order-answer-the-product-question-with-a-code-intel, Revisit 2026-12-06); there is no --profile flag. Step 1 of runtime/residuals 2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box is rewritten with the flag and the state of Stage 4b (first set: code-intel inconclusive, full kill; second set stopped 2026-12-08); the residual stays open for steps 2 to 4. Decision filed in the overseer repository: overseer/design "Stage 4b selects tools with --only-tool; no --profile flag; the validation backlog's step 1 is rewritten, not dropped".
