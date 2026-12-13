---
kind: entry
status: in-force
title: Promoting the background-job wake hook, and how to measure it later (2026-11-10)
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `research/wake-hook-promotion-20261110` on 2026-12-14.**

Goal: sessions that start a long `run_command` job should end their turn and wait for the companion hook's wake ("Stop hook feedback", text `codescout background job @bg_N ended: ...`). They should not poll, sleep or schedule a wake. Related: [[cs-hint-transcript-mining-20261107]], [[hint-visibility-channels-20261109]]. Open measurement: bug `08f1bb0cb68ec514` (`docs/issues/2026-11-10-wake-hook-promotion-effect-on-polling-is-unmeasured.md`), which holds the close rule.

## Parts

- [[promoting-the-background-job-what-was-changed-2026-11-10]] Promoting the background-job: What was changed (2026-11-10)
- [[promoting-the-background-job-baseline-before-the-change]] Promoting the background-job: Baseline (before the change)
- [[promoting-the-background-job-how-to-repeat-it-suggested-date]] Promoting the background-job: How to repeat it (suggested date: 2026-11-17 or later)
- [[promoting-the-background-job-limits]] Promoting the background-job: Limits
- [[promoting-the-background-job-not-done-possible-next-step]] Promoting the background-job: Not done, possible next step
- [[promoting-the-background-job-script-1-pairing-main-vs]] Promoting the background-job: Script 1: pairing, main vs subagent, reads before the wake (mine_wake2.py)
- [[promoting-the-background-job-script-2-timing-of-the-first]] Promoting the background-job: Script 2: timing of the first read before the wake, and starts with no wake (mine_wake3.py)
