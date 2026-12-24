---
kind: entry
status: adopted
title: 'Measure the readme served once: do repeat opens of a box print fewer bytes, 7 days after the release?'
closed: 2026-12-24
created: 2026-11-28
entry_kind: experiment
log:
- '2026-11-28 parked created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-24 parked -> adopted codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
source: runtime/residuals 2026-11-28-readme-served-once-eight-minors-and-three-follow-ups-left
status_since: 2026-12-24
when: next
---

**Question:** after the readme is served once per session, do the second and later opens of a box in one session print fewer bytes than the first open, as the design claims? The design (`docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md`) measured on 2026-11-28: 750 repeat opens a week, about 1.5 MB.

**Instrument:** the `call:box` rows of the usage database. Since 2026-11-28 they carry `output_bytes`. Compare, per session, the bytes of the first open of a box with the bytes of its later opens, for the seven days from 2026-11-28 to 2026-12-05.

**Blind spot:** a session on a binary older than the `rb.sh` build of 2026-11-28 prints the readme in full each time, and a session needs `/mcp` for the server side of the `/clear` fix (`f2cffdab2`). Count only sessions that ran the new binary. Rows from before 2026-11-28 have no `output_bytes`.

**When run:** add the command and the result here, then close the entry `adopted` or `dropped`, and file a follow-up if the saving is below the design's claim.

## Closed

Adopted by the operator on 2026-12-24 (the operator's decision log, entry 2026-12-24-readme-served-once-in-codescout-the-operator-adopted-it-the). The mechanism works and stays. The saving is about 1 percent of the design's estimate.

**Command:** `python3 repeat_opens.py .codescout/usage.db "2026-11-28 08:42" "2026-12-24 17:10"` (attached). Against the first open of the same box in the same session:

| Gap since the last open | Repeats | Median first | Median later | Net saved |
|---|---|---|---|---|
| up to 10 min | 40 | 5517 B | 3933 B | 31786 B |
| up to 60 min | 10 | 4438 B | 3505 B | -99 B |
| over 60 min | 57 | 5707 B | 5530 B | 10609 B |

The first seven days (to 2026-12-05) hold 20 repeats and 12312 B net. A direct test on 2026-12-24 with a new session id: six boxes printed 1.6 to 3.5 KB less on the second open.

**Why the estimate was wrong:** it counted a hook. Of the 828 keyed opens before the release, 550 were on `bugs`; the companion's `SubagentStart` hook runs `box bugs --json` for each subagent, and no agent reads that text. Count callers before you count opens.

**After an hour the open is about full size again.** Likely the compaction re-arm of the design; not traced per session.

**Blind spots:** all opens by the bare key `bugs` are left out, an agent's too. Codex sessions are left out, they always get the readme. A row does not record `--json`, so other JSON opens before 2026-12-22 are still counted.

No follow-up is filed: a redesign would gain a few KB a week.
