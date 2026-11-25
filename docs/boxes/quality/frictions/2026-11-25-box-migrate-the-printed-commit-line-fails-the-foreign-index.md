---
kind: entry
status: inbox
title: 'box migrate: the printed commit line fails the foreign-index guard'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box migrate
---

The commit line that migrate prints starts with a blanket git add. The guard that refuses an index carrying another session's paths refuses it. Workaround used: git reset -q, list the files with git status --porcelain -uall, git add by name in batches of 30, then commit with CODESCOUT_BIN set to the new build.
