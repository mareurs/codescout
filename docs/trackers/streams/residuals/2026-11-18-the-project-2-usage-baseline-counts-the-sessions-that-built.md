---
kind: entry
status: done
title: The project 2 usage baseline counts the sessions that built the runner
closed: 2026-11-21
created: 2026-11-18
direction: memory-and-surface
entry_kind: finding
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: .codescout/usage.db
status_since: 2026-11-21
---

**What we learned:** the baseline [[2026-11-18-usage-doc-actions-through-mcp-and-codescout-py-runs-14-days]] cannot yet answer the question "do agents use the script path". Three reasons follow. Each was read from `.codescout/usage.db` on 2026-11-18 between 19:00 and 19:10 UTC.

1. **The window compares unequal times.** The first `run_command` row whose command holds `codescout py` is from 2026-11-17 06:18:13 UTC. The first with `codescout box` is from 2026-11-17 11:02:31 UTC. So the 14-day window gives `doc` 14 days and the script path less than 2 days.
2. **The runs come from the builders.** Eight session ids have a row with `codescout py` or `codescout box`: `305b2f32` (52 rows) and four of its subagents (6, 5, 2 and 1 rows), `9ba5c9a4` (31 rows), the session that made this finding, `65d9443f` (3 rows: two opened the box to read it, and one is the measuring query itself), and one session that was not identified, `c6ef0ce8` (1 row). `305b2f32` built the runner and `9ba5c9a4` built the box (memories `research/python-script-runner-state-20261117` and `box-pattern-state`).
3. **The `doc` calls are concentrated.** In the window of the baseline (rows at or after 2026-11-04 18:54:03), the `doc` calls grouped by root session (the part of `cc_session_id` before a `/`; a subagent has the id `<session>/<agent>`): 2 to 5 calls, 11 root sessions (37 calls); 6 to 20 calls, 12 (144); 21 to 100 calls, 22 (1207); more than 100 calls, 7 (4759). That is 6147 calls from 52 root sessions, and the 6 most active root sessions made 4654 of them (75.7%).

**Correction (2026-11-18, same day):** the first text of point 3 counted `cc_session_id` values as sessions (131 ids, 6130 calls, 72%). A value with a suffix is a subagent of a root session, so the 131 ids are 52 root sessions. Session `305b2f32` found it ([[2026-11-18-the-usage-measurement-counts-subagent-ids-as-sessions-and]]); the groups above were re-run here from `usage.db`. Point 2 lists ids on purpose: it names the subagent ids of `305b2f32`.

**What it changes:** a decision rule for project 2 should count from the first day the script path existed and compare rates per day. It should leave out the sessions that built the script path and the session that measures. It should look at the sessions with long chains of `doc` calls, because a script replaces many calls only there.

**Method:** read-only queries with `sqlite3 -readonly .codescout/usage.db` on the table `tool_calls`: `min(called_at)` for the rows whose `json_extract(input_json, '$.command')` holds each phrase; a `group by cc_session_id` over the rows with either phrase; and a count of the `doc` rows per `cc_session_id`, put into the five groups above.

**What the instrument cannot see:** the same as the baseline: it records this machine only; it matches the text of a command, so each count is a lower bound; a run made inside a verb or a script is not a row. One more limit: reading moves the counts. `codescout box` had 36 rows in the baseline and 44 about ten minutes later. The session that made this finding added three rows with a phrase in that time: two opened the box, and one was the measuring query, because the text of that query holds the phrases it searches for. The verb `measure-usage` has the same effect: each run of it is one `codescout box` row.

**Where it bears:** the open residual [[2026-11-18-project-2-has-a-baseline-but-no-decision-rule]].

**What would close it:** the decision entry for project 2 says how its rule treats the availability window and the builder sessions.

**Closed 2026-11-21:** the decision entry [[2026-11-21-project-2-step-6-an-action-leaves-the-mcp-list-when-it-had]] says how the rule treats both: the window starts on the first day of the path and the rate is per day, and the builder root sessions are left out. `measure-usage` has `--since` and `--exclude-session` for this (landed at `c032220ce`). The third point of this entry, a look at the sessions with long chains of `doc` calls, is not built.
