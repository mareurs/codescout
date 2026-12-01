---
kind: entry
status: open
title: Onboarding writes .gitignore at the project root, not the git root, and hands a commit line that fails outside a git repository
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
severity: low
status_since: 2026-12-01
---

## Summary

`ensure_gitignore_lines` (`src/tools/onboarding.rs`) updates `<project root>/.gitignore` and returns `git -C <project root> add -- .gitignore && git -C <project root> commit ...`. Two cases go wrong. A workspace member (a project inside a repository whose git root is above it) gets a `.gitignore` of its own that git never reads for the opt-in, so the derived-index line does not opt the checkout in. A project outside any git repository gets a commit line that fails.

## Symptom

In a member directory the opt-in does not take effect after the commit line runs. In a non-git directory the agent runs a `git -C` line that exits with "not a git repository".

## Reproduction

Onboard a project that is a subdirectory of a repository, and a project in a plain directory with no `.git`; read `gitignore_commit` in each response.

## Root cause

The root used is the project root; no git root is resolved, and no check says whether the directory is a git repository before the commit line is built.

## Evidence

Final review of the generated-map branch (item M8). The onboarding prompt now tells the agent to run no commit line when the directory is not a git repository (`src/prompts/source.md`, "Finish"), which covers the second case in text only.

## Fix

Resolve the git root of the project root; write the lines there, or return no `gitignore_commit` and say so in `gitignore_note` when there is no repository.

## Tests added
