---
kind: entry
status: done
title: 'forward-test: a case sha taken from the friction file''s first commit is the box move, not the filing day'
closed: 2026-12-24
created: 2026-12-15
entry_kind: friction
log:
- '2026-12-15 open created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the plan pinned each case to the last commit before `git log --diff-filter=A` of the friction file. For 7 of 9 old frictions that first commit is `6122c6ede` (2026-12-09, "move runtime/recon to codescout/recon"), so seven cases got one sha. The unit test used commits on three different days and passed. Only a run of `forward.py plans` on the real repository showed it.

**What I did:** the sha is now the last commit before the day of the entry's `created:` line (`case_sha`, test pinned to that rule). The spec was edited in the same change.

**Worth keeping:** a git-derived date of a file that a box ever moved is the date of the move; read the date the entry itself records, and run a new date rule on real data before any paid run.

## Closed

Learned: the rule or the fact is written where the evidence points. Docstring says a box move changes the first-commit date. (scripts/evals/recon-friction-replay/forward.py:95 case_sha docstring)
