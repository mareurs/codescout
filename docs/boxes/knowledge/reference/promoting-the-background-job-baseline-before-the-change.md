---
kind: entry
status: in-force
title: 'Promoting the background-job: Baseline (before the change)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Scope: transcripts of the codescout project in `~/.claude`, `~/.claude-sdd`, `~/.claude-kat`, `~/.claude-stef`, files modified in the 7 days before 2026-11-10, main sessions and `subagents/` files. 1,069 codescout background starts by raw count, 835 wakes delivered. Pairing a start with its wake by `@bg_` handle worked for 624 starts (the rest had no `output_id` the regex could read).

| Measure | Main sessions | Subagents |
|---|---|---|
| Paired starts | 523 | 101 |
| Woken by the hook | 440 (84%) | 0 (by design) |
| Clean flow: wake, no read or sleep first | 375 (72%) | n/a |
| Read the job before the wake | 78 (script 2) / 87 (script 3) | 58 |
| Sleep, `tail --pid` or `ScheduleWakeup` while the job was open | 90 | 88 |
| Started with no wake in a session that got other wakes | 83 (cause not found) | n/a |

- Early reads (script 3): 87; calls between start and first read: 1:18, 2:14, 3:15, 4:5, 5:3, 6+:32; seconds to the first read: median 88, p90 439.
- `Monitor` tool calls: 0. `ScheduleWakeup`: 95. `CronCreate`: 3.
- Long foreground `run_command` calls (gate, cargo, pytest, with-slot, rb, mutation-probe): 709 background and 401 foreground below 300 s and 256 foreground at 300 s or more for main sessions; 89, 68 and 264 for subagents. Whether the foreground ones were short in practice was not checked.
- The two counts of reads before the wake (78 and 87) come from two scripts that pair slightly differently. Compare like with like: use the same script before and after.

**Part of:** [[promoting-the-background-job-wake-hook-and-how-to-measure-it]]
