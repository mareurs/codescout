---
kind: entry
status: landed
title: A plain `git add` of six paths left four of them unattributed (`not-staging`), the pathspec commit refused them as another session's, and only changed content cleared it
closed: 2026-11-21
created: 2026-11-21
entry_kind: friction
status_since: 2026-11-21
archived: 2026-11-28
---

### U-61 — A plain `git add` of six paths left four of them unattributed (`not-staging`), the pathspec commit refused them as another session's, and only changed content cleared it

**Valid:** dated 2026-11-21

**When:** 2026-11-21, session `22ef6ed8`, one command: `git add -- <six paths>`, all written by this session through codescout tools.

**Observed (`$git_dir/session-stage-log`):** two paths got a row under this session, `docs/PROBES.md` (`named`) and `scripts/gate-ram-evict.sh` (`named`). Four got `-` with the route `not-staging`: `scripts/gate_pool_log.py`, `scripts/slot-pool.sh`, `tests/gate-slot.sh`, `tests/test_gate_pool_log.py`. The pathspec commit was then refused: `it captures content another session wrote ... theirs: <those four>`. Staging them again with identical content changed nothing. After I changed each file's content (a real comment edit) and ran `git add` again, the new blobs got rows `named` under this session, and the commit passed.

**Mechanism, reproduced 2026-11-21** in a throwaway repo with the real hook (`scripts/post-index-change-stage-log.sh`) and 60 new files added one by one by one session: with no other process, 60 of 60 rows are `named`. With three other processes calling the hook in a tight loop (a stand-in for peers' index writes, parent not a staging verb), 58 of 60 rows are `-` with route `not-staging`. The hook records a pair that is in the index and not in the log under the route of whoever runs first. When an observer's run lands between the stager's index write and the stager's own run, the stager's later run finds the row and carries it over (`[ -n "$owner" ]` keeps it; only a `retained` row yields to a named claim). That is why re-adding identical content changed nothing and a new blob did.

**Neither half is enough alone (corrected 2026-11-21):** the same run with a private copy of the hook that holds an exclusive `flock` for its whole run gave 60 of 60 `-`/`not-staging`, so a lock does not fix the order. The sentence that stood here, that the cause was the order and not a lost update on the `mv`, was wrong in part. With the replace rule below and no lock, 23 of 60 rows stayed unowned and 37 were `named`: two runs replacing the log file lose rows, a second measured cause. With the rule and the lock, 60 of 60 were `named`.

**Rejected:** a pathspec commit of content edited after `git add` leaving such a row. Measured: the commit passed and no row was written (consistent with the early return for a foreign `GIT_INDEX_FILE` at the top of the hook; not traced).

**Not shown:** which process wrote the four unattributed rows in my own incident, and how often an overlap happens without the artificial observer load. The mechanism fits the incident; it is not proven to be its cause. 334 `-`/`not-staging` rows (all `retained`) are in this checkout's log now.

**Cost:** about six calls and one operator decision (re-stage with changed content, or `--no-verify`). The commit sequence doc lists the repair for a split hunk, not for a whole file.

**Severity:** med.

**Status:** fixed in `cd628f747` (operator chose the timestamp column, 2026-11-21).

**Fix:** `scripts/post-index-change-stage-log.sh` writes column 6 on a new row, the microsecond time its run began reading the index. A staging run replaces an unowned, non-retained `not-staging` row for a path it names only when the row's time is at or after the index mtime, so an unseen earlier actor's pair is never claimed and a row with no time is never replaced. The run holds an exclusive `flock` on `session-stage-log.lock`, waiting at most 5 seconds and never failing the git command. Red first: the three race assertions and the lock case in `tests/hooks-discrimination.sh`; guards: an unseen actor's pair stays unowned, a row without a time stays unowned. Stress after the fix, 60 adds and three observers: 60 of 60 `named` (58 of 60 unowned before). Suites: `hooks-discrimination` 445, `commit-mine` 85, pre-push guard 412, install-hooks population 33, all passed; gate lanes all exit 0.

**Not shown:** the real rate of overlapping runs without the artificial observer load; the behaviour on a host without `flock` (the code skips the lock, no case runs it); the five-second bound under a stuck holder. A row whose time is later than a second index write by another process is not replaced, on purpose, so a rare unattributed row can remain; the repair is still to stage a changed blob.
