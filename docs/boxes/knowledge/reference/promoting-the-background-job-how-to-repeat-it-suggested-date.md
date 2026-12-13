---
kind: entry
status: in-force
title: 'Promoting the background-job: How to repeat it (suggested date: 2026-11-17 or later)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

1. Pick the window start: sessions that began after the rebuild on 2026-11-10 (about 11:30 local; the exact time was not recorded). In both scripts replace the line `cut = time.time() - 7 * 86400` with a fixed epoch, for example `cut = 1794306600.0` (compute it with `date -d '2026-11-10 11:30' +%s`).
2. Run both scripts with `python3 -I <script>.py` from a directory that holds no other Python files. They are read-only. They read `~/.claude*/projects/-home-marius-work-claude-codescout/**/*.jsonl`.
3. Compare with the baseline table. A fair reading needs the same script on both sides.
4. Say what the window includes: peer sessions that started before the rebuild keep the OLD server binary until `/mcp` or a restart (`scripts/peer-sessions.sh` showed many sessions with `cs REPLACED`), so they still see the old hint. Sessions on the old binary dilute the effect. Check the binary state of the sessions in the window, or restrict to sessions that started after the rebuild.

Decision rule I would use (my choice, not tested): the hint worked if clean flow rises well above 72% and early reads within 3 calls fall well below 47, on a window long enough to hold at least 200 paired main-session starts. A flat result means the hint is not the lever; look at the wake text itself and at the spawn-time context idea below.

**Part of:** [[promoting-the-background-job-wake-hook-and-how-to-measure-it]]
