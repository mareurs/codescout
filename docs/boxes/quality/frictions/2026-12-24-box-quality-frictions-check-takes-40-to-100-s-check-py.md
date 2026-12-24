---
kind: entry
status: fixed-verified
title: 'box quality/frictions check takes 40 to 100 s: check.py starts one codescout process per entry, so a foreground call at the default timeout is cut'
closed: 2026-12-24
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-24 inbox -> fixed-verified codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
session: b892625b-8a92-4e23-915e-eaaea917e1f7
severity: low
status_since: 2026-12-24
tool: run_command
---

**Seen 2026-12-24:** a foreground `codescout box quality/frictions check` was cut at 60 s with no output. The same call in the background ended after 1m40s (user 25.7 s, sys 36.5 s, machine load about 50) with 271 entries. usage.db: the successful runs of 2026-12-22 took 39 to 76 s, one of 2026-12-24 took 72 s.

**Cause, read at the bytes:** `main` in `docs/boxes/quality/frictions/scripts/check.py` builds `docs` with one `codescout.doc.get(id=..., full=True)` for each row of `admit.entry_rows(root)`, terminal entries included, and each call runs one `codescout` subprocess. In the live process tree the core check had handed over to `check.py` after about 4 s; the rest of the time was the script. The time grows with every entry ever filed.

**Direction, not tried:** read all entries in one call, or read the files directly. The copy of the script in a consumer repository has the same loop: 32 entries took 19.5 s.

## Now

Fixed in 1821cfefe on the branch `fix/frictions-check-one-read`, not merged into `experiments`. `check.py` and `admit.py` share one reader: one `box list --all --json`, and the file texts from disk. The same collection: 100 s and 54 s before, 1.6 s after, with the same findings. After the merge: sync the copies of the consumer repository with its `scripts/sync-frictions-box.sh`.

## Closed

Fixed in 6f0a41340 on `experiments`: `check.py` and `admit.py` read all entries with one `box list --all --json` and take the texts from disk. Replayed with the installed binary on the same collection: 100 s and 54 s before, 1.6 s and 3.7 s after, with the same findings; the consumer repository's 32 entries went from 19.5 s to 1.0 s. `admit` was changed the same way and is covered by its tests only.
