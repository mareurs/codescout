---
kind: entry
status: inbox
title: Each box edit call takes about 7 seconds because it refreshes the derived index, so five corrections to filed entries cost about 35 seconds
tags:
- box
- latency
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
tool: box edit
---

**What happened:** Five consecutive `codescout box quality/frictions edit <entry> --old ... --new ...` calls ran in one shell command. The log shows one `derived index refreshed` line per call with refresh_ms of 6,293, 6,037, 6,402 and 6,434, and each call also loaded the 11 classifier rules from librarian.toml again.

**Why it matters:** a session that corrects its own notes after new measurements (the normal case) pays this per edit. `edit` has no batch form, so an agent either accepts the wait or rewrites a whole section in one call.

**Unverified:** whether the refresh is needed after a body-only edit.

**Worth keeping:** skip the index refresh when only a body changes, or accept several --old/--new pairs in one call.

## Evidence (auto)

- row 468704 · read_file · il1_read_overlaps_symbol · 2026-11-26 14:46:59.984 · source range overlaps named symbol(s): 'loaded_skills', 'scan_from_event' — hint: Use symbols(name='loaded_skills', include_body=true) to read the body directly. Pass force=true to read the raw line r
