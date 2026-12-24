---
kind: entry
status: done
title: 'onboarding-refactor: two memories give the Setup A/B harness a branch and worktree that no longer exist'
closed: 2026-12-24
created: 2026-12-01
entry_kind: friction
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Memories `research/setup-ab-eval` and `research/setup-ab-eval-live-screen` say the Setup A/B harness is on local branch `research/setup-ab-eval`, checked out at `.codex/worktrees/4b34/codescout`. On 2026-12-01 neither the branch nor the directory exists, `tools/setup-ab-eval/` in the main checkout holds only `__pycache__`, and no `sab-*` image is in the local docker list (nine `sab-tpl-*` volumes are). The code is in git history at the parent of `89b895005`. The evidence directory `setup-ab-data` is there.

**What I did:** planned the A/B without that harness.

**Worth keeping:** a memory that names a worktree or branch as a location needs a check that the location exists; git history is the only stable address.

## Closed

The stale location was corrected on 2026-12-25.

Evidence: docs/boxes/knowledge/reference/setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete.md:15
