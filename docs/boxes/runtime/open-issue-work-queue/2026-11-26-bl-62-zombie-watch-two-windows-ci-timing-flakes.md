---
kind: entry
status: open
title: 'BL-62: ZOMBIE WATCH: two Windows CI timing flakes'
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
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
