---
kind: entry
status: open
title: The half-made worktree refusal does not cover interactive runs, the file tools or a cd to a variable
created: 2026-12-24
entry_kind: residual
log:
- '2026-12-24 open created codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
status_since: 2026-12-24
---

**What is left:** `refuse_half_made_worktree` (`src/tools/run_command/inner.rs`, 57d8ee798) refuses a foreground or background command whose `cwd` or opening `cd` is a folder below `.worktrees/` with no working `.git` link. Two doors stay open (`interactive: true` is now covered by `4d0376dab` via shared `check_half_made_worktree` in `src/tools/run_command/interactive.rs`): the file tools (`edit_file`, `create_file`, `read_file` on a path in such a folder), and a `cd` to a path held in a variable or with `..`.

**Why it was left:** the recorded case (2026-12-22) used the `cwd` parameter, and a cut `git worktree add` now deletes its folder in 40 of 40 trials, so such a folder should be rare.

**Pick it up when:** a call through one of these doors acts on the main checkout from a half-made worktree.
