---
kind: entry
status: fixed-verified
title: 'the analyze-usage skill and the codescout pika are outdated: neither reads the result-fact columns of usage.db, so a failed command, a hold or a background exit is invisible to them'
tags:
- usage-db
closed: 2026-12-03
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-03 inbox -> fixed-verified codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: high
status_since: 2026-12-03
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

## Closed

Both readers of `usage.db` now name every column and read the result facts.

- The skill: `codescout:3d4b5ffd2` slims `.claude/skills/analyze-usage/SKILL.md` to about 150 lines, states what the data is (door rows, `client_name`, `outcome` against a failed command, `command_held`, retention), counts `recoverable_error` beside `error` (6443 rows against 594 on one machine), and runs 7 queries that were checked on the real `usage.db`. The guard test `analyze_usage_names_every_column_open_db_creates` fails when `open_db` gains a column the skill never names, as the "To do" asked; a mutation that removed one column made it fail by name.
- The pika: `claude-plugins:b1beda0a` updates `buddy/skills/codescout-pika` (queries, tests, SKILL.md). The predicate tests now run the SQL of `queries.sql` itself, and a new predicate reads `command_exit` and `command_timed_out`.

Not done: the pika has no predicate for `command_held` (no row on this machine to check it against), and the pika change is committed but not live in the profiles until `release.sh` runs.
