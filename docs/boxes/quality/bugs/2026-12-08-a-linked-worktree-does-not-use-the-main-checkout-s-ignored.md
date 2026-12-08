---
kind: entry
status: open
title: A linked worktree does not use the main checkout's [ignored_paths], so its index covers a different file set than main's
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
severity: med
status_since: 2026-12-08
anchors:
- src/config/project.rs#default_ignored_patterns sha256:26b592c26d64317bd440ab9683437928f7b8f88b6786573f23e74155d347cb03
---

## Summary
`.codescout/project.toml` is gitignored, so a linked worktree has none and falls back to `default_ignored_patterns`. The main checkout's `[ignored_paths]` list does not apply there. `codescout index` in the worktree then embeds files that main excludes, and `semantic_search` handles `.claude/` differently.

## Symptom
`codescout index --verify` in `.worktrees/index-verify-worktree` (branch index-verify-worktree, base dfb1b42eb): `expected_files 6022, missing_count 129, orphan_count 1` (`.claude/skills/analyze-usage/SKILL.md`). With main's `project.toml` copied into the worktree for one run: `expected_files 5913, missing_count 19, orphan_count 0`.

## Root cause
The defaults include `.claude`; main's list replaces the defaults and does not. `.codescout/workspace.toml` has an inherit rule for worktrees, and `[ignored_paths]` has none.

## Fix
Not made.
