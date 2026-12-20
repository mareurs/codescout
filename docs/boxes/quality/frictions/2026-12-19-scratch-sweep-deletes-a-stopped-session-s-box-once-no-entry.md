---
kind: entry
status: fixing
title: 'scratch sweep deletes a stopped session''s box once no entry is open: closed entries and their close reasons vanish unlogged'
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:3567f29b-1014-4ba6-8667-16fe7a9dfe5a'
- '2026-12-20 inbox -> fixing fix/triage-wave-a-b (04f279a2a)'
session: 3567f29b-1014-4ba6-8667-16fe7a9dfe5a
severity: low
status_since: 2026-12-20
tool: box
---

**What happened:** `sweep_one` in `src/cli/boxes/scratch.rs` (about lines 1823-1829) treats a non-live session whose box is not fresh and has `count == 0` and no open entries as terminal and calls `remove_box(&dir, ScratchAction::RemovedTerminal)` at once. `open` holds only live rows, so a box whose entries are all closed qualifies. The closed entries, with their close reasons, go with the directory. Nothing logs them: `EXPIRED_LOG` gets lines only for open entries dropped at the 14-day TTL.

**Effect:** a later reader cannot audit what a stopped session filed or closed in its scratch box. In one check, 3 of 5 sessions that had stopped 1-2 days earlier had no scratch directory at all, while a box with an open entry was still there. The session-start text says "Entries expire 14 days after the session stops", which is untrue for closed entries.

**Possible fix:** log closed entries to `EXPIRED_LOG` too before `RemovedTerminal`, or keep a box with closed entries until the TTL.

**Worth keeping:** to audit a stopped session, read git, the tracked boxes and the transcript. Do not count on its scratch box.

## Now

Fixed on branch `fix/triage-wave-a-b` in commit `04f279a2a`: `sweep_one` keeps dead scratch boxes containing closed entries (unlisted) until `SCRATCH_TTL_DAYS` (14 days), while still removing empty boxes after the fresh guard and terminal boxes at TTL. Pending Rust test run (disk slots currently full) and merge/rebuild verification.
