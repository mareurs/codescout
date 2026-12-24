---
kind: entry
status: done
title: 'forward-test: the funnel matched only the full path, the design says path or basename'
closed: 2026-12-24
created: 2026-12-15
entry_kind: friction
log:
- '2026-12-15 open created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the design says `reported` is true when the final text names the truth path "or its basename". `funnel` tested `truth in text` (full path only). I saw it only when I read the 54 final answers: `doctor.rs:709` was booked as not reported. The tests I wrote pinned the full path and passed.

**What I did:** `reported` now uses `plan_leaks` (path, or basename as a whole word), with a test. Both scores are in the measurement entry (path only 21/27 and 21/27; basename 22/27 and 23/27).

**Worth keeping:** when a design names two forms of a match, write one test per form before the first run; a result read after the run cannot be pre-registered.

## Closed

A general habit that names nothing of this repository. One test per form of a match that a design names.
