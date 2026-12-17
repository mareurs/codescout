---
kind: entry
status: dropped
title: 'box add loses races for HEAD to other sessions: make the move idempotent and retry it'
closed: 2026-12-17
created: 2026-11-26
entry_kind: lesson
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:post-release-d16'
status_since: 2026-12-17
---

**What happened (E7b-3 Task 7):** `box add` in a box with `commit: new-entries` commits each entry. On a repository where several sessions commit all the time, the commit failed with `fatal: cannot lock ref 'HEAD': is at <sha> but expected <sha>` five times in 77 adds. The entry file stayed in the working tree, uncommitted, and `ledger-to-box.py apply` stopped with exit 1.

**What worked:** `apply` writes only the entries that are not present (an entry holds `**Old id:** <id>`), so a loop of `apply` until exit 0 finishes the move (it took 5 tries). The files left uncommitted go into the final commit by name.

**Rule:** a bulk box write must be idempotent on a source key, and its driver must retry. Count the entries in `HEAD` (`git ls-tree -r HEAD --name-only | grep -c <box>/`) as well as on disk before you call the move done.

## Closed

The failure mode changed: `HEAD_MOVED` in `src/cli/boxes/commit.rs` refuses without a commit and leaves the file in the working tree. The bulk driver `ledger-to-box.py` is gone, and `trackers apply` is idempotent. Checked 2026-12-17.
