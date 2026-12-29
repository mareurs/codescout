---
kind: entry
status: in-force
title: 'Setup A/B: the task CLAUDE.md is not loaded under --setting-sources local (measured 2026-11-04)'
created: 2026-12-29
entry_kind: reference
log:
- '2026-12-29 in-force created codescout:11524cc6-514a-433f-9da3-1e332885a596'
revisit_by: 2027-03-29
status_since: 2026-12-29
---

**Moved from the topic `research/setup-ab-eval-task-claude-md-loading-20261104` on 2026-12-29.** The topic was never committed on a branch. The text is as it was written then; later facts are in the related entries.


Peer bug: docs/issues/2026-11-04-setting-sources-local-skips-the-project-claude-md.md (id b8c35dc28bd3e8dd). I re-measured it two ways.

## Probe (Haiku 5.5, `--tools ""`, repo with CLAUDE.md, CLAUDE.local.md, .claude/CLAUDE.md, one token each; 2 runs per cell, same result in both runs)
| `--setting-sources` | tokens the model saw (CLI 2.1.309 and 2.1.318 alike) |
|---|---|
| `local` | CLAUDE.local.md only |
| `user,local` | CLAUDE.local.md only |
| `project,local` | CLAUDE.md, .claude/CLAUDE.md, CLAUDE.local.md |
| no flag | all three |
Auth: harness token via CLAUDE_CODE_OAUTH_TOKEN (default profile OAuth was expired). Cost under 0.01 USD in total. Scripts: job tmp probe2/run.sh, run2.sh (not in git).

## Stored study runs (setup-ab-data/study/runs, 48 cs-p* runs)
- 0 of 48 have a "Contents of /testbed/CLAUDE.md" block. Positive control: the full arm shows "Contents of /run/config/CLAUDE.md (user's private global instructions...)".
- 16 of 48 contain the text, always as a tool result (the agent read the file itself): Opus bare 11/12, Opus cs 1/6, Opus full 2/6, Sonnet bare 0/12, Sonnet cs 1/6, Sonnet full 1/6. So exposure differs by arm for Opus (uncontrolled).

## Which task images have a CLAUDE.md (docker run --entrypoint sh, no network)
- Yes: cs-p01/04/07/08/15/19, armpre cs-p18 (all "# Working in this repository" + TASK.md), rust-analyzer-22789 (upstream CLAUDE.md, 1795 bytes).
- No: ruff-15309/15626, ripgrep-2576, nushell-13831, tokio-6603, coreutils-6575, bat-1892, axum-691. obscura-* have AGENTS.md only (not read by the CLI).
- So the defect touches the cs-p* study and rust-analyzer-22789; the multilang tasks have no task CLAUDE.md.

## Not measured
Effect on any pass rate or cost. The task CLAUDE.md holds build/test commands.

## Fix implications
`project,local` would load only CLAUDE.md in task images (DROP_NAMES removes .claude/, AGENTS.md, .codescout/, .buddy/ from task trees), but a daily-setup arm that puts onboarding in the tree must re-check what `project` loads. Operator decision. arms.py now has a v2 profile (`project,local`, arms.py:160-162) that loads the task CLAUDE.md; v1 (`local`) stays the default (arms.py:149).

## Relations

**Relates to:** [[setup-a-b-audit-of-how-the-codescout-arms-used-codescout-in]]
