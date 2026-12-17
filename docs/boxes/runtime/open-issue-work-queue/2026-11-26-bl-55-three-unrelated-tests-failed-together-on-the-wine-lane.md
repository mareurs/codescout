---
kind: entry
status: dropped
title: 'BL-55: Three unrelated tests failed together on the wine lane under load'
closed: 2026-12-17
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** BL-55
**Task:** three unrelated tests failed together on the wine lane under load — the reference case for "flaky by wall clock" vs "defect load exposes" (`F-78`)
**Status:** open
**Status note:** open
**Bug:** 05b157e0c38b765a
**Phase:** 3

### BL-55 — Three unrelated tests failed together on the wine lane under load

**Status:** open

**Valid:** dated 2026-08-29

`docs/issues/archive/2026-08-26-wine-lane-flakes-under-load-on-three-tests.md`. Believed genuine
wall-clock flakiness with no defect underneath — and that belief is now load-bearing, because
this session used it as the contrast class that (wrongly) explained a *real* defect: an
`embed_one_batch` `try_join!` race that load merely exposed (`bug-fix-session-log:F-78`,
fixed `21174425`). Distinguishing "flaky by wall clock" from "defect that load exposes" is the
actual work here, and this bug is the reference case for the former.

### Closed

Swept 2026-12-17. The linked bug 2026-08-26-wine-lane-flakes-under-load-on-three-tests is wontfix, closed 2026-09-24. Nothing is left to sequence.
