---
kind: entry
status: dropped
title: The shared index showed staged changes that nobody in this session staged
closed: 2026-12-17
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (E7b-3 Tasks 3 and 5):** twice, before a commit, `git diff --cached --name-only` listed paths I had not staged: a staged deletion of a box entry that exists on disk and in `HEAD`, and two files of `docs/evals` at a version older than `HEAD`. Several sessions use one index. `git restore --staged -- <path>` reset exactly those paths and left the working tree alone, and the commit then held only my paths.

**Expected:** the index of a session holds only what that session staged. The hook `refuse an index commit carrying another session's staged paths` did not fire, because I committed with a pathspec.

**Repro:** run many `box add` calls while another session commits; list `git diff --cached --name-only` before the commit.

**Rule:** read `git diff --cached --name-only --no-renames` before every commit, and reset the paths that are not yours with `git restore --staged`.

## Closed

Swept 2026-12-17. Covered by the bug 2026-12-01-a-peer-session-s-commit-captured-this-session-s-in-flight (mitigated) and the staging-by-name bug (mitigated).
