---
kind: entry
status: fixed-verified
title: 'box knowledge/adr check takes 30 to 67 s: its check.py starts one codescout process per entry'
closed: 2026-12-25
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-25 inbox -> fixed-verified codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
session: b892625b-8a92-4e23-915e-eaaea917e1f7
severity: low
status_since: 2026-12-25
tool: run_command
---

**Measured 2026-12-24:** `codescout box knowledge/adr check` took 30.6 s for 46 entries (user 8.7 s, sys 7.7 s). usage.db holds one run of 67 s on 2026-12-23 and one cut at 60 s.

**Cause, read at the bytes:** `entries` in `docs/boxes/knowledge/adr/scripts/check.py` runs one `codescout.doc.get(..., full=True)` per row, and each starts a process. The frictions box had the same loop; 6f0a41340 replaced it with one `box list --all --json` and the texts from disk (`entries_in_full` in `admit.py`): 100 s to 1.6 s.

**Direction:** the same change here. Check first which fields of the `doc.get` answer this script reads; it is longer than the frictions one.

## Now

Fixed on the branch `fix/adr-check-one-read` (2026-12-25), not merged: one `box list --all --json`, the texts from disk. Same machine and hour: 8 to 15 s before, 2.1 to 2.3 s after. 106 tests pass; 10 mutations, all killed; `heal` replayed on a real entry gave back the committed file byte for byte.

**Found on the way:** `doc.find` leaves out superseded entries by default, so F7, F8 for a superseded entry and the repair of `heal` never ran on the real box. The check now prints 46 more findings: 45 F8 (citations of the 3 superseded entries, more than half in probe records and archives) and one F1 (a proposal closed as `superseded`). No earlier finding is gone. Those 46 are not repaired: a citation in a living document needs the successor, and the records may need a place in the evidence list of `check.py`.

## Closed

Fixed in e5fcf068e on `experiments` (local) and timed there after the merge: one list call, the texts from disk; 8 to 15 s before, 2.3 s after. The check also sees superseded entries now, so it prints 46 findings that were hidden; they are not repaired.
