---
kind: entry
status: inbox
title: 'the analyze-usage skill and the codescout pika are outdated: neither reads the result-fact columns of usage.db, so a failed command, a hold or a background exit is invisible to them'
tags:
- usage-db
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: high
status_since: 2026-11-22
tool: usage.db
---

Operator decision of 2026-11-22: update both, not now, and keep this at high.

**What is known (read 2026-11-21 and 2026-11-22):**
- `command_exit`, `command_timed_out`, `output_bytes` and `client_name` appear only in `src/usage/`, `scripts/friction-probe.py` and one test of `run_command`. A search of `../claude-plugins` found none, so the codescout pika does not read them ([[2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as:FR-2]]).
- The `analyze-usage` skill (`.claude/skills/analyze-usage/SKILL.md`) does not read them either. It points to `scripts/friction-probe.py` for failing commands ([[2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as:FR-2]]).
- Two columns came later and no reader of that skill or the pika knows them: `command_held` (a `run_command` held for acknowledgement, `ee2a75158`) and the exit of a background job, now written into `command_exit` of its start row (`2b9612324`).
- `outcome` reads `success` for a failed build, a failed test, a timeout and a refusal, so any analysis built on `outcome` alone counts them as passes.

**Not measured:** how far the skill and the pika differ from the current schema beyond those columns. The operator calls them very outdated; no diff was run.

**To do when taken:** read the schema of `open_db`, list every column the skill and the pika ignore, update both, and add a test that fails when `open_db` gains a column that neither names (the skill already has such a test for its clear step: `analyze_usage_clear_step_names_exactly_the_tables_open_db_creates` in `src/usage/db.rs`).

Related: [[2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as:FR-2]] (`2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as`), [[2026-11-10-usage-db-cannot-show-what-the-agent-saw:FR-3]] (`2026-11-10-usage-db-cannot-show-what-the-agent-saw`).
