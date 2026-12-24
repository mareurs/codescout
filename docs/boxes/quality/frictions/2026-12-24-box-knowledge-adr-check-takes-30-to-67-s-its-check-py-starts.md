---
kind: entry
status: inbox
title: 'box knowledge/adr check takes 30 to 67 s: its check.py starts one codescout process per entry'
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
session: b892625b-8a92-4e23-915e-eaaea917e1f7
severity: low
status_since: 2026-12-24
tool: run_command
---

**Measured 2026-12-24:** `codescout box knowledge/adr check` took 30.6 s for 46 entries (user 8.7 s, sys 7.7 s). usage.db holds one run of 67 s on 2026-12-23 and one cut at 60 s.

**Cause, read at the bytes:** `entries` in `docs/boxes/knowledge/adr/scripts/check.py` runs one `codescout.doc.get(..., full=True)` per row, and each starts a process. The frictions box had the same loop; 6f0a41340 replaced it with one `box list --all --json` and the texts from disk (`entries_in_full` in `admit.py`): 100 s to 1.6 s.

**Direction:** the same change here. Check first which fields of the `doc.get` answer this script reads; it is longer than the frictions one.
