---
kind: entry
status: done
title: 'context-engineering: staged a new collection by directory and hit the recorder; the lesson forbidding it was not read before the first commit'
closed: 2026-12-24
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** after the first `box add`, `git add docs/boxes/context-engineering/claude-patterns/` staged one entry file. The commit was refused: "it captures content another session wrote … blanket add — the staging command did not NAME these paths". The file was this session's own.

**What I did:** followed the refusal's remedy: `git reset -q -- <path>`, then `git add -- <path>`, then the commit (`c5e68a58c`). Every later commit of the session staged by name.

**Worth keeping:** the open lesson [[2026-12-06-carbon-migration-commit-a-staged-rename-by-naming-both-paths]] already says "never by directory". `codescout box recon lessons` prints it only when recon runs, so a session that commits before its first recon pays for it once. Read the lessons before the first commit of a session, not only before a dispatch.

## Closed

Learned: the rule or the fact is written where the evidence points. The refusal names blanket add and its remedy; [[2026-12-06-carbon-migration-commit-a-staged-rename-by-naming-both-paths]] states the rule.

Evidence: scripts/pre-commit-foreign-index.sh:698
