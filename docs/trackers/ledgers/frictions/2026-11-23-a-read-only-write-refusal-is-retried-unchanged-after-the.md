---
kind: entry
status: inbox
title: 'a read-only write refusal is retried unchanged after the error was read: 10 of 11 repeats (healthy-gates judged it at n=4)'
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
session: ab5874e5-66de-42da-9a88-16ee3bebe252
severity: low
status_since: 2026-11-23
tool: edit_file
---

Measured 2026-11-23 on usage.db, whole retained window (since 2026-11-09), err_family write_blocked_read_only: 47 refusals; every message carries the workspace= and ack remedies. For the 11 refusals whose next call in the same session was a refusal again, 10 started AFTER the error returned (started_at >= the error's called_at), and 1 was a parallel batch. So the repeats are retries after reading, not a parallel-call artefact. Of the next calls, 25 of 47 carried workspace= (the remedy agents use); none carried ack. Last 7 days: 26 refusals in 11 sessions, immediate-repeat rate 0.308 (friction-probe.py --days 7), the highest of any family with n >= 5. docs/trackers/frictions/healthy-gates.md judged this family healthy at n=4 ('each recovered in one call'): that judgment no longer holds. Not known: why the agents retry (no transcript read), and whether a shorter message that leads with workspace= would change it. The text is in src/util/path_security.rs:1413. Query: tool_calls where err_family='write_blocked_read_only', next call by session_id and id.
