---
kind: entry
status: fixed-verified
title: 'scratch sweep deletes a stopped session''s box once no entry is open: closed entries and their close reasons vanish unlogged'
closed: 2026-12-20
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:3567f29b-1014-4ba6-8667-16fe7a9dfe5a'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-20 fixing -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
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

Fixed on `experiments` in commits `1a804a237` and `d87cada1b`: `sweep_one` keeps dead scratch boxes containing closed entries (unlisted) until `SCRATCH_TTL_DAYS` (14 days), while still removing empty boxes after the fresh guard and terminal boxes at TTL. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

## Closed

Replayed 2026-12-21 on the installed release binary built 2026-12-20 22:26 (fix 1a804a237): a scratch box of a session that is not live, with every entry closed, was kept after a `codescout box` run when its newest file was 3 days old, and removed when it was 15 days old, so the 14-day retention holds and the sweep was running. Residual: none.
