---
kind: entry
status: fixed-verified
title: The commit guard reads --pathspec-from-file as a blanket add, and the migrating-trackers skill tells the agent to use it
tags:
- commit-guard
- trackers
closed: 2026-11-28
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
- '2026-11-28 inbox -> fixed-verified codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
session: beaa3221-07bf-4eb9-b2b0-bced02a5f63c
severity: med
status_since: 2026-11-28
tool: git commit
---

Step 8 of the migrating-trackers skill says: git add --pathspec-from-file=<names>, then git commit --pathspec-from-file=<names>. The pre-commit guard 'refuse a pathspec commit carrying content another session wrote' recorded that staging as 'blanket add ... --pathspec-from-file' and refused the commit, naming all 16 of my own files as 'theirs'. The way out was git reset --pathspec-from-file, then git add with the 16 names on the command line, then the commit (the commit itself may keep --pathspec-from-file). 2026-11-28, c9c427e48. Wanted: the recorder treats --pathspec-from-file as naming its paths (the list is explicit), or the skill says to add by name.

## Closed

Fixed in c6acd5e52 (experiments, 2026-11-28): argv_paths in scripts/post-index-change-stage-log.sh reads a --pathspec-from-file list (=<f>, two words, NUL separated) as the paths the add names, so the guard no longer files the stager's own paths as a peer's. Stdin (-) and an unreadable file stay blanket forms. Verified by four new cases in tests/hooks-discrimination.sh, red first, then passed=455 failed=0; the old case that pinned the unnamed route moved to the stdin form. The migrating-trackers skill's step 8 (add --pathspec-from-file) now works as written.
