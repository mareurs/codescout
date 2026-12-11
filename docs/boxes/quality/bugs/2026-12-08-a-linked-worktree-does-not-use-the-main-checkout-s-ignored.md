---
kind: entry
status: fixed
title: A linked worktree does not use the main checkout's [ignored_paths], so its index covers a different file set than main's
anchors:
- src/config/project.rs#default_ignored_patterns sha256:26b592c26d64317bd440ab9683437928f7b8f88b6786573f23e74155d347cb03
closed: 2026-12-11
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: med
status_since: 2026-12-11
---

## Summary
`.codescout/project.toml` is gitignored, so a linked worktree has none and falls back to `default_ignored_patterns`. The main checkout's `[ignored_paths]` list does not apply there. `codescout index` in the worktree then embeds files that main excludes, and `semantic_search` handles `.claude/` differently.

## Symptom
`codescout index --verify` in `.worktrees/index-verify-worktree` (branch index-verify-worktree, base dfb1b42eb): `expected_files 6022, missing_count 129, orphan_count 1` (`.claude/skills/analyze-usage/SKILL.md`). With main's `project.toml` copied into the worktree for one run: `expected_files 5913, missing_count 19, orphan_count 0`.

## Root cause
The defaults include `.claude`; main's list replaces the defaults and does not. `.codescout/workspace.toml` has an inherit rule for worktrees, and `[ignored_paths]` has none.

## Fix
Indexing and verification use an explicit worktree `[ignored_paths].patterns` list first, then the main checkout's list, then the global configuration and defaults. An explicit empty list in the worktree clears the ignores. Inheritance reads the main file at index time and leaves the worktree's file alone.

Reproduced and verified on 2026-12-11 in a real disposable Git worktree. Before the fix `index --verify` included `generated/wire.rs`, and `index` refused the resulting oversized scope. With the fix verification excludes that file and the build succeeds. The smoke replay also exercised an explicit empty list, a malformed inherited list, and missing config files.

The regression test covers changes to the main list in an existing agent and the worktree override. `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `6bafd6f370eed6860ffa8b3b47a30698566cea90` (`experiments`)
- **patch-id:** `f7a47e67ff3a48c5aa91c3d8b60d990ce26526a5`

## Closed

The CLI replay confirmed that the worktree build and verification use main's ignore list and that an explicit local override takes precedence. The complete development gate passed.
