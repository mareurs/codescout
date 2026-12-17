---
kind: entry
status: fixed
title: 'tracker-hygiene nudge is silent for 30 days after a sweep and reads the session''s cwd: 0 of 1091 session starts carried it'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 open -> fixed codescout:e2e-d16'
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

## Progress, 2026-12-17

- The reading-root defect is reproduced and fixed. A test in `session-start.test.sh` showed that a session at the repository root nudged and one in a subfolder did not. `readHygieneDue` now reads the box at `git rev-parse --show-toplevel`, with the cwd as the fallback. Fix `c67c2576` in claude-plugins (`main`), released in `codescout-companion` 1.27.6 (`e4f610d6`, local).
- The signal that does not wait for the due date is built: claude-plugins `4307f54d`, released locally as `codescout-companion` 1.27.7 (`041d980b`; `main`, not pushed). Measured first: the root view costs 1.5 s and each `box list` call 20 to 70 ms, so the detector takes 2.6 s of which the hook cannot spare any. Design: a detached helper, `hooks/d16-refresh.mjs`, runs `d16_collections.py` at most once a day and writes the rows to `$XDG_STATE_HOME/codescout/hygiene/<hash of the repository root>.json`; `session-start.mjs` only reads that file and adds one line (`TRACKER HYGIENE: N running collections hold entries past their stale_after (a, b, c, and N-3 more)`). It stays silent for 7 days after a sweep (the entries a sweep keeps are known), ignores a cache older than 7 days, skips worktrees and repositories with no `docs/boxes`, and gives way to the overdue line. One detector, no second implementation. It costs law D (one line a session while the collections stay stale) and one state file.
- Checked: 10 new cases in `session-start.test.sh` (102 of 102 pass); two mutations (quiet window set to -1, the empty-rows test removed from the guard) each failed exactly one new test; a real run in this repository: the first start was silent and started the helper, the next start named 7 collections, and `git status` shows no new file.

## Closed

Fixed in two parts: the reading root (claude-plugins c67c2576, 1.27.6) and the stale-collections line between sweeps (claude-plugins 4307f54d, local on main).
