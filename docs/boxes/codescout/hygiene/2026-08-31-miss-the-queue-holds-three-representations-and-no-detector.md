---
kind: entry
status: done
title: 'Miss: the queue holds THREE representations, and no detector compares the two that drifted'
closed: 2026-12-25
created: 2026-08-31
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-23 — Miss: the queue holds THREE representations, and no detector compares the two that drifted

**Verdict:** miss — a drift class no live detector can see, found only because a repair
walked into it.

**Valid:** dated 2026-08-31

**Rests on:** `get_guide("tracker-conventions")` § *One entry format, never two*; this
sweep's repair of `open-issue-work-queue.md` (`9a892c2a5976e296`).

## Closed

the queue is a box, with one representation per entry

Evidence: docs/boxes/runtime/open-issue-work-queue/readme.md
