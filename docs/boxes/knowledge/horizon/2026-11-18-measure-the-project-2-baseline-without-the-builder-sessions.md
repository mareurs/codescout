---
kind: entry
status: dropped
title: Measure the project 2 baseline without the builder sessions
closed: 2026-12-24
created: 2026-11-18
entry_kind: experiment
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-12-24 open -> dropped codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-12-24
when: now
---

**Question:** do agents that did not build the script path use it? Project 2, which takes `doc` actions out of the MCP surface, starts only after a measurement shows that they do.

**Rests on:** [[2026-11-18-project-2-has-a-baseline-but-no-decision-rule]]

**Why the baseline does not answer it:** the finding [[2026-11-18-the-project-2-usage-baseline-counts-the-sessions-that-built]] in `residuals` holds the numbers. In short: the script path existed for less than 2 of the 14 days, its runs came from the sessions that built it, and 6 of 52 root sessions made 76% of the `doc` calls (4654 of 6147). The first text of this entry counted ids and said "6 of 131 sessions made 72%"; a `cc_session_id` with a suffix is a subagent, not a session ([[2026-11-18-the-usage-measurement-counts-subagent-ids-as-sessions-and]]).

**Instrument:** the table `tool_calls` of `.codescout/usage.db`, read by the verb `codescout box residuals measure-usage`.

**What the instrument cannot see:** it records this machine only. It matches the text of a command, so each count is a lower bound, and a run made inside a verb or a script is not a row. A query that searches for a phrase is itself a `run_command` whose text holds that phrase, and each run of the verb is one `codescout box` row, so a measurement adds to what it counts.

**Plan:**

1. Count from the first row of each phrase, not from a fixed number of days, and report a rate per day.
2. Leave out the sessions that built the runner and the box, and the session that measures.
3. Report the `doc` calls per session in groups. The target of a script is a session with a long chain of calls.
4. Run it again after the script path has been available for the window that the decision rule names.

**Not run.** Steps 1 to 3 need options that the verb `measure-usage` does not have today.

## Closed

Obsolete: this unrun experiment gated the start of Project 2's staged `doc`-over-MCP removal, and `83e5e114a` removed `doc` and `librarian` from the MCP surface unconditionally ([[2026-12-20-doc-and-librarian-are-door-only-in-every-project-the-staged]]).
