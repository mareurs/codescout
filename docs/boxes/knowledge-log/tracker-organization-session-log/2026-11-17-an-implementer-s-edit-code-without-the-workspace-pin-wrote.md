---
kind: entry
status: open
title: An implementer's edit_code without the workspace pin wrote into the shared main checkout
created: 2026-11-17
entry_kind: friction
status_since: 2026-11-17
---

## F-8 — An implementer's edit_code without the workspace pin wrote into the shared main checkout

**Valid:** dated 2026-11-17

**Observed:** during the entry-log work (plan `docs/superpowers/plans/2026-11-17-entry-log.md`, executed 2026-11-17 in `.worktrees/entry-log-20261117`) one implementer subagent issued an `edit_code` call without the `workspace` pin. The edit landed in the MAIN checkout (`src/librarian/lifecycle/entry.rs`), which other live sessions share. The implementer noticed, reverted it with `git checkout -- <file>` in the main checkout, and redid the edit in the worktree. The controller then verified that `src/librarian/lifecycle/` in the main checkout had no change.

**Cost:** none this time, because no peer had an uncommitted edit in that file. A `git checkout --` on a shared checkout deletes any peer's uncommitted change to the same file without a trace.

**Cause (read, not tested):** every dispatch brief said "never call `workspace(action="activate")`; pin calls with `workspace=<worktree>`". The brief did not say that this includes `edit_code`, whose edits are the writes that matter most. After the incident every brief said "pin EVERY codescout call, including `edit_code`", and told the implementer to run `git -C <main> status --short -- src/` after the first edit. No further incident in 8 later dispatches.

**Rests on:** the SDD ledger of the plan (git-ignored, removed with the worktree).

**Index row:** | F-8 | 2026-11-17 | med | process-gap | mitigated | **An implementer's `edit_code` without the workspace pin wrote into the shared main checkout** — the briefs named `activate` and pinning but not that pinning covers the write tools; a `git checkout --` in a shared checkout is the unsafe repair |
