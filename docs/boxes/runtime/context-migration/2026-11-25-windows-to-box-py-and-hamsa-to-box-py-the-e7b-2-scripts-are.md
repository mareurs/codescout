---
kind: entry
status: done
title: 'windows-to-box.py and hamsa-to-box.py: the E7b-2 scripts are evidence, not tools'
closed: 2026-12-17
created: 2026-11-25
entry_kind: script
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Where:** `docs/research/data/2026-11-25-e7b2-windows-to-box.py` and `docs/research/data/2026-11-25-e7b2-hamsa-to-box.py`, with the approved mapping `docs/research/data/2026-11-25-e7b2-hamsa-statuses.json`.

**What they did:** moved `windows-platform-support` (37 entries, a table of rows with `WIN-n`) and `prompt-hamsa-audit-log` (53 audits, 50 params rows) into the boxes `windows` and `prompt-hamsa`, 1:1 with `verify` (53 of 53 for hamsa). They are the first two instances of the method that `ledger-to-box.py` generalises.

**Do not run them again as they are:** both name the old folder `docs/trackers/ledgers/...`, and boxes now live in `docs/boxes/<box>/<key>/`. Read them for the method: a `table` mode to look, a `proposal` mode for the operator, `apply` that refuses until the mapping is complete, and `verify` after.

**Specific to hamsa:** the status judgment is human (outcome is free text), so the operator approved a table of 53 statuses before `apply`; the script proposed only 18 of 53 by text matching.

## Closed

Swept 2026-12-17. Both scripts and the statuses file exist under docs/research/data/; the sources are gone from docs/trackers; boxes quality/windows and codescout/prompt-hamsa exist.
