---
kind: entry
status: blocked
title: 'After 2027-01-02: did one build at a time help, or do runs give up after 30 minutes?'
created: 2026-12-26
entry_kind: residual
log:
- '2026-12-26 open created codescout:fa612236-1abb-479c-8c03-015abbe31113'
- '2026-12-28 open -> blocked codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
revisit_by: 2027-01-02
status_since: 2026-12-28
---

**Since:** 2e6d6cece (2026-12-26), `CODESCOUT_GATE_ONE_BUILD=1` on the laptop: one build at a time.

**Check, a week later, in `~/.local/state/codescout/gate-pool.log`:** the count and `waited_s` of `turn_waited`, the count of `turn_refused`, and the hours in which two leases overlap (before: 4.8 of 21.7 leased hours in 48 h). Leases that still overlap come from worktrees with the old scripts, or from named slots.

**If `turn_refused` is frequent:** a full gate took 38 minutes on 2026-12-26, more than the 30-minute wait (`CODESCOUT_GATE_POOL_WAIT_S`), so raise the wait or let a long gate give way.

**Not covered:** a `cargo` command that no script started, and a rust-analyzer that started before `checkOnSave = false`.
