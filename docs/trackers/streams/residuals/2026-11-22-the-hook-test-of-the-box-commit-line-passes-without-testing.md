---
kind: entry
status: open
title: The hook test of the box commit line passes without testing a Codex session or an exported context file
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** The test `the_printed_line_commits_through_the_repos_own_commit_guard` (`src/cli/boxes/write.rs`, line 2309, helper `as_session`) sets `CLAUDE_CODE_SESSION_ID` but not `CODEX_SESSION_ID` or `CODESCOUT_CONTEXT_FILE`. When the test runner has one of those set (a Codex session, or an exported context file), `session_context.py` returns "conflicting", both sessions get the owner `-`, and the guard exits 0: the test passes without testing the refusal of another session's staged paths. A global `core.hooksPath` or a missing `python3` has the same effect.

What would close it: `env_remove` `CODEX_SESSION_ID`, `CODESCOUT_CONTEXT_FILE` and `CODESCOUT_USAGE_DB` in the test, and assert that the stage log holds a `sid-a` row for the path, so that a test that ran no guard goes red.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
