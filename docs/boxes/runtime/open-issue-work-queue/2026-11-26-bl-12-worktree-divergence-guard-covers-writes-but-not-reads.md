---
kind: entry
status: done
title: 'BL-12: worktree divergence guard covers writes but not reads'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-12
**Task:** worktree divergence guard covers writes but not reads
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-15-worktree-guard-covers-writes-but-not-reads]]
**Next:** Fixed + archived 2026-08-16 as a notice, not a refusal. Both blocking dilemmas in the file were artefacts of not reading the consumer: the 38-site cost is really 133, and the 'cheap' sentinel would have suppressed SESSION_OPENING_GUIDE. Spun off a new bug — guard_worktree_write is dead code in production (1523556488a95de2).

### BL-12 — worktree divergence guard covers writes but not reads
**done**
