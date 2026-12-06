---
kind: entry
status: open
title: 'carbon-migration: the Stage 4b harness, its branch and its images are gone; only the tree survives in history'
created: 2026-12-06
entry_kind: friction
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-06
---

**What happened:** Decision A and the validation backlog ([[2026-12-04-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]]) plan the Stage 4b eval on top of the Setup A/B harness, and the memories `research/setup-ab-eval*` say the harness lives on branch `research/setup-ab-eval` in `/home/marius/.codex/worktrees/4b34/codescout`. On 2026-12-06: that branch exists neither locally nor on `origin`, the worktree path does not exist, and `docker images` holds no `sab-*` image (0 matches). The harness tree survives at `89b895005^:tools/setup-ab-eval/` (reachable from `experiments`; 89b895005 "chore(eval): extract Setup A/B from experiments", 2026-11-25). `git fsck --unreachable` shows no setup-ab commit after the extract, so that tree is the newest harness this repository holds. The raw evidence stays at `/home/marius/work/claude/setup-ab-data/`.

**What I did:** Read `arms.py` from `89b895005^`: the arms are `bare`, `cs`, `full`; `cs` mounts the companion plugin (`--plugin-dir`), so its hard-deny hooks are on, and `CODESCOUT_ARGS = ["start", "--debug"]` has no `--only-tool`. A code-intel arm is a new arm: native tools plus `codescout start --only-tool` x7, without the companion. Reported to the operator before any build.

**Worth keeping:** before planning on top of an extracted harness, check that its branch, worktree and images still exist; a memory's "current location" line can name a branch that was deleted later.
