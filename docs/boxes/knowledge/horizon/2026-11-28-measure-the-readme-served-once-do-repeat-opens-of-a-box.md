---
kind: entry
status: parked
title: 'Measure the readme served once: do repeat opens of a box print fewer bytes, 7 days after the release?'
created: 2026-11-28
entry_kind: experiment
log:
- '2026-11-28 parked created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
revisit_by: 2026-12-05
source: runtime/residuals 2026-11-28-readme-served-once-eight-minors-and-three-follow-ups-left
status_since: 2026-11-28
when: next
---

**Question:** after the readme is served once per session, do the second and later opens of a box in one session print fewer bytes than the first open, as the design claims? The design (`docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md`) measured on 2026-11-28: 750 repeat opens a week, about 1.5 MB.

**Instrument:** the `call:box` rows of the usage database. Since 2026-11-28 they carry `output_bytes`. Compare, per session, the bytes of the first open of a box with the bytes of its later opens, for the seven days from 2026-11-28 to 2026-12-05.

**Blind spot:** a session on a binary older than the `rb.sh` build of 2026-11-28 prints the readme in full each time, and a session needs `/mcp` for the server side of the `/clear` fix (`f2cffdab2`). Count only sessions that ran the new binary. Rows from before 2026-11-28 have no `output_bytes`.

**When run:** add the command and the result here, then close the entry `adopted` or `dropped`, and file a follow-up if the saving is below the design's claim.
