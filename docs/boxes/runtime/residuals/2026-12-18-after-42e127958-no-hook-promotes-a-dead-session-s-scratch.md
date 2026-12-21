---
kind: entry
status: open
title: 'after 42e127958 no hook promotes a dead session''s scratch: every automatic root-view call is --json, so only a bare codescout box does'
created: 2026-12-18
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
status_since: 2026-12-18
---

Verified 2026-12-17 in claude-plugins/codescout-companion/hooks: fetchRootView (hot-view.mjs:55) and scratch-pointer.mjs:91 both run `codescout box --project <root> --json`; no hook runs a bare `codescout box`. Since 42e127958 (`skeleton::is_bare_view` is false under --json) `scratch::promote_dead` runs only for a bare call, so friction and residual entries of dead sessions are promoted only when an agent or the operator runs plain `codescout box` in the main checkout (the SessionStart nudge "run codescout box" leads to it). The operator chose this contract (0d01c6d49). Not measured: how many entries now wait past an hour. Open choice: a hook that runs one bare `codescout box` in the main checkout, or accept the nudge path.

**Promoted from:** scratch box of session b813118c-f716-451e-aaf0-9aa35cbac831, entry 2026-12-17-after-42e127958-no-hook-promotes-a-dead-session-s-scratch (moved by the root view of session 53442150-b8fe-42da-8e11-5db8672645c2)
