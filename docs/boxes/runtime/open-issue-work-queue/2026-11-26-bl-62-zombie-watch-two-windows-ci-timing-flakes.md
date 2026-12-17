---
kind: entry
status: dropped
title: 'BL-62: ZOMBIE WATCH: two Windows CI timing flakes'
closed: 2026-12-17
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** BL-62
**Task:** ZOMBIE WATCH: two Windows CI tests flake on wall-clock/race assumptions
**Status:** open
**Status note:** open (**watch, not work**) — check the wine skip-list first; [[bug-fix-session-log:W-64]] took it 32 → 8 with every survivor classified
**Bug:** [[2026-08-07-windows-ci-timing-flakes-block-the-gate]]
**Phase:** 3

### BL-62 — ZOMBIE WATCH: two Windows CI timing flakes

**Status:** open — **watch, not work.** **Valid:** conditional — until a wine/MSVC lane fails again

`docs/issues/archive/2026-08-07-windows-ci-timing-flakes-block-the-gate.md`, `status: zombie`.
Related to [[2026-11-26-bl-55-three-unrelated-tests-failed-together-on-the-wine-lane:BL-55]] by **symptom**, not by established cause. Before treating it as live,
check whether either test is already retired: `bug-fix-session-log:W-64` took the
windows-gnu skip-list from 32 entries to 8 with every survivor classified. The
discriminator [[2026-11-26-bl-55-three-unrelated-tests-failed-together-on-the-wine-lane:BL-55]] exists to draw — "flaky by wall clock" vs "a defect that load
exposes" — applies here too.

### Closed

Swept 2026-12-17. The entry was a watch, not work. The linked bug 2026-08-07-windows-ci-timing-flakes-block-the-gate is mitigated and closed 2026-09-24. Not checked: whether a wine or MSVC lane failed since. File a new bug if one does.
