---
kind: entry
status: open
title: 'tracker-hygiene nudge is silent for 30 days after a sweep and reads the session''s cwd: 0 of 1091 session starts carried it'
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
related:
- '2026-12-17-no-sweep-covers-the-running-collections-a-collection-whose'
severity: low
status_since: 2026-12-17
---

**What happens:** the operator does not see the tracker-hygiene nudge. Between 2026-11-15 and 2026-12-17, 0 of 1,091 session-start blocks of this repository carried `TRACKER HYGIENE: sweep overdue`.

**Why** (verified 2026-12-17):
- The banner fires only when the greatest `next_sweep_due` of the entries of `docs/boxes/codescout/hygiene` is today or earlier (`session-start.mjs`, `readHygieneDue`).
- The last sweep, `2026-11-30-sweep-2026-11-30`, is `done` and sets `next_sweep_due: 2026-12-30`. So the banner is silent for 30 days after every sweep. It is working as written.
- Nothing is said in between. The window held the stale collections of [[2026-12-17-no-sweep-covers-the-running-collections-a-collection-whose]] and the banner could not name them.

**Also, from the code and not run:** `readHygieneDue(cwd)` reads `input.cwd` (`session-start.mjs:25`), not the root of the repository. A session that starts in a subfolder looks for `docs/boxes/codescout/hygiene` under that subfolder and finds no date, so it is silent. Not reproduced.

**What is missing:** a signal that does not wait for the due date: when the hook already knows that collections went stale (it asks `codescout box --json` for the hot view), it can say so in one line and name the count. The fix for the reading root is a call to `git rev-parse --show-toplevel`, as the hot view does.

**Severity:** low as a defect of code, because the banner does what the skill says; the gap is that the skill promises a sweep every 30 days and nothing else.
