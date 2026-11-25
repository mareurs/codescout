---
kind: entry
status: known
title: run_command repeats a 2.5 KB worktree notice twice in every result until the project is activated
build: codescout 0.15.0, branch experiments
closed: 2026-11-18
created: 2026-11-18
entry_kind: friction
log:
- '2026-11-18 open created codescout:9ba5c9a4-0aa8-42a4-9b85-cb26912f6230'
- '2026-11-18 open -> known codescout:9ba5c9a4-0aa8-42a4-9b85-cb26912f6230'
severity: low
status_since: 2026-11-18
surface: run_command, the workspace notice 'Reads are resolving against ...'
---

**Did:** In a checkout with about 30 linked git worktrees, I called `run_command` (for example `git worktree list`, `git rev-parse experiments`, a gate script) in the main checkout without having activated a project in this session. My first `workspace(action="activate")` call had failed with `missing 'path' parameter`, so no project was activated yet.

**Expected:** A short notice, once, or one line that names the fix (`workspace(action="activate", path=...)`). Not the same long text on every call.

**Got:** Every `run_command` result carried the notice twice: once as a prefix of `stdout` (`Reads are resolving against "<project>". This repo also has linked git worktrees [...]`) and once more as the field `_workspace_notice`. Each copy lists the absolute path of every linked worktree, about 2.5 KB per copy, so about 5 KB per call.

**Repro:** n/n. It happened on every `run_command` call (about ten in a row) until a `workspace(action="activate", path="<project>")` call succeeded; after that the notice did not appear again.

**Evidence:** The tool results of this session, kept in the session transcript by the sender.

**Cost:** About 50 KB of context in ten calls with no new information after the first one. No wrong edit and no retry, so the severity is low. The cost grows with the number of worktrees.

**Known?** Yes, fixed on `experiments`: the list is capped at three sorted worktrees and ends with `and N more; git worktree list names all` (commits `6b592f735` and `58b004645`, merged in `aafd9fe19`; bug `0456c40e89b43d5c`). Checked live on 2026-11-18 after `./scripts/rb.sh` and `/mcp`: with 42 worktrees the notice lists three paths and `and 26 more`. The notice still appears in two places (stdout prefix and `_workspace_notice`), by design.

**Idea:** Print the notice once per session, or cap the list at three worktrees and name the number of the others. Keep it in one place, either the stdout prefix or `_workspace_notice`.
