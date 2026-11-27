---
kind: entry
status: fixed-verified
title: 'box migrate: the printed commit line fails the foreign-index guard'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

The commit line that migrate prints starts with a blanket git add. The guard that refuses an index carrying another session's paths refuses it. Workaround used: git reset -q, list the files with git status --porcelain -uall, git add by name in batches of 30, then commit with CODESCOUT_BIN set to the new build.

## Closed

Fixed by b4f432640. Root cause, measured in scratch repos with the real hooks: migrate printed git add -A -- <folders>; the recorder of ownership (scripts/post-index-change-stage-log.sh) knows a path only when the git add command line names it, and a folder names none, so every path was recorded as owner - and pre-commit-foreign-index.sh refused git commit -- <folders>. It refused even with no peer staged. The line now lists the paths with git ls-files and passes them to git add through xargs -0; a peer file staged at that time stays staged, and names with spaces work. Test: the_printed_line_commits_through_the_repos_commit_guard (red with the old line, green with the new); cli::boxes:: 940 passed. Not verified: a full migrate --apply on a large tree (the test uses a small fixture), and repos that run other guards.
