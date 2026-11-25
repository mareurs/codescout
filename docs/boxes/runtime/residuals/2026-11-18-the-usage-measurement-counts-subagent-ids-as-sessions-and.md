---
kind: entry
status: done
title: The usage measurement counts subagent ids as sessions and phrase mentions as runs
closed: 2026-11-20
created: 2026-11-18
direction: memory-and-surface
entry_kind: finding
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: .codescout/scripts/residuals/measure-usage.py
status_since: 2026-11-20
---

**What is open:** the measurement `2026-11-18-usage-doc-actions-through-mcp-and-codescout-py-runs-14-days`, and the verb `measure-usage` that made it, count two things wrongly. Both were found on 2026-11-18 by reading rows of `.codescout/usage.db` read-only (window from 2026-11-04 18:54:03; the database has grown since the filed measurement).

**1. A subagent id is counted as a session.** `cc_session_id` holds `<session>` for a main session and `<session>/<agent>` for a subagent. 833 distinct ids in the window are 97 root sessions (740 ids carry the suffix). So "832 sessions" is 97 sessions, and `doc` through MCP comes from 52 root sessions, not 131. The six most active root sessions made 75.7% of the `doc` calls (4654 of 6145).

**2. A phrase in a command is counted as a run.** 136 `run_command` rows hold `codescout py`, `codescout call doc` or `codescout box` in their text. By a pattern that asks for the phrase at the start of a command or after `;`, `&`, `|` or `(`, and that drops `git commit`, `git log`, `grep` and `cat <<` lines, 70 are invocations and 66 only mention the phrase (commit messages, ledger reports written with a heredoc, searches). The pattern is mine and is not tested; it is a count, not a proof for each row.

**What the 70 invocations say:** they come from 3 root sessions, and each was directed by the operator toward this work. `305b2f32` built the runner (38, with two subagent ids); `9ba5c9a4` ran a live check of the box on 2026-11-18 (14); `65d9443f` designed the horizon box (18). By kind: `box` 42, `codescout py` 19, `codescout call doc` 9. Of the 19 `py` rows, 18 are the builder's and 1 is `py ... clean` from `9ba5c9a4`. So no session that nobody directed has run a script through `codescout py`, in the 1.5 days since the first invocation (2026-11-17 10:59). That is no evidence of adoption, and no evidence against it: the window is short and every user was a builder or a designer of the path.

**What the instrument cannot see:** this machine only. A run made inside a verb or a script is not a row. The queries of this check are themselves `run_command` rows that hold the phrases, so a measurement adds to what it counts; they are mentions by the pattern above.

**What would close it:** `measure-usage` counts root sessions and invocations (not ids and not mentions), and a new measurement supersedes the filed one. The plan of [[2026-11-18-measure-the-project-2-baseline-without-the-builder-sessions]] needs this first. The sessions in the experiment `2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per` are corrected in an addendum of that entry.
