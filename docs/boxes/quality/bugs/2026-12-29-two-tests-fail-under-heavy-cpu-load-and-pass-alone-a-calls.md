---
kind: entry
status: open
title: 'Two tests fail under heavy CPU load and pass alone: a_calls_fanout_budget_follows_the_projects_tool_timeout and native_recorded_session_poll_waits_for_delayed_row'
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-29
---

**Seen 2026-12-29** during a filtered lib test run (`1,101 passed, 3 failed` at host load average ~35, branch `tree-depth-and-bg-overflow`, commit `6cf06cffb`):
1. `a_calls_fanout_budget_follows_the_projects_tool_timeout` — gives its fast member ~1 s of wall-clock real time, so heavy CPU contention trips the budget.
2. `native_recorded_session_poll_waits_for_delayed_row` — failed in the same loaded run.
3. The third failure in that run was already tracked under [[2026-12-14-stock-observer-wire-records-pinned-effects-and-rootless-api]].

**Verification:** Both tests passed `3/3` consecutive isolated runs on the exact same compiled binary once load dropped.

**Fix direction:** Use deterministic paused-time (`tokio::time::pause()`) or generous wall-clock headroom so these tests do not flake under concurrent workspace compilation load.
