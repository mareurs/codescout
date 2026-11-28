---
kind: entry
status: fixed-verified
title: '`run_command` timeouts and failing commands are recorded as `success`'
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-2
friction_kind: silent-failure
log:
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: high
status_since: 2026-11-28
tool: run_command
---

## FR-2 — `run_command` timeouts and failing commands are recorded as `success`

**Valid:** dated 2026-11-10

**Kind:** silent-failure (instrument) · **Tool:** `run_command`, `usage.db` · **Severity:** high

**Status:** open

**Fix (instrument, partial):** committed in `71af942f1` (patch-id `15e4b2dcea6d18427202725674902b5ad952c1d8`), 2026-11-11. `scripts/friction-probe.py` now reads `exit_code` and `timed_out` from the stored result (an MCP content list) and reports them beside the error counts. Measured: 2,132 of 36,014 readable `run_command` successes failed (2,033 non-zero exits, 99 timeouts; 5.9%), a floor. `outcome` is unchanged. The schema change that records the facts on every row is in `8b9e1c7f2` (see [[quality-frictions:FR-3]]), so a server without `--debug` is counted too once it runs that build. `analyze-usage` and the pika do not read the columns yet.

`outcome` records whether the tool delivered a result, not whether the command passed. All 314 `run_command` rows whose output contains `timed_out` have `outcome='success'` (149 of them with `timed_out: true`). A text-pattern match also finds at least 1,734 success rows with a non-zero `exit_code`. Example: row 221568 ran `cargo test`, which exited 101, and the row says `success`. So `scripts/friction-probe.py` cannot see failed builds, failed tests or timeouts.

**Re-measured 2026-11-21** (`usage.db`, `tool_calls`, `called_at` 2026-11-13 to 2026-11-21 UTC, all clients, read-only SQL; `scripts/friction-probe.py` was not run). `command_exit` is filled on 89% to 95% of the daily `run_command` rows from 2026-11-14. Rows with a non-zero exit are 6.2% of the rows that carry an exit (964 of 15,456 over 2026-11-14 to 2026-11-20; 4.9% to 7.1% per day). Since 2026-11-13 there are 1,004 rows with a non-zero exit and 10 with `command_timed_out=1`, and all 1,014 read `outcome='success'`.

**Two blind spots remain, found 2026-11-21.** Of the `claude-code` `run_command` rows read `success` with no `command_exit` and no `command_timed_out`, 773 split into 621 background starts (`run_in_background=1`) and 152 `pending_ack` refusals of the dangerous-command gate (recursive deletes and forced branch deletes). (1) No background-start row carries an exit (0 rows); the row ends when the tool returns the `@bg_*` handle, so a build, a test run or `gate.sh` that fails in the background is not in the 6.2%, which is a floor. Whether the job's end is recorded elsewhere, for example by a later call that reads `@bg_N`, was not checked. (2) A `pending_ack` refusal runs no command and is recorded as `success`. **Gap (2) fixed 2026-11-22** in `ee2a75158` (patch-id `3f792576539da5edec2208273a1054945fe51b44`): a new column `command_held` is 1 on a `run_command` row whose answer was a `pending_ack` and NULL otherwise; `outcome` is unchanged, so no rate that reads `outcome` moves. `scripts/friction-probe.py` names such a row `pending_ack refusal` from the column, before it tests `run_in_background`, and needs no stored output. Only servers on this build write the column; old rows stay NULL, so for them the probe keeps its text match on `output_json`. **Gap (1) fixed 2026-11-22** in `2b9612324` (patch-id `46171494e64c84058a6f9f76b3526f0d0c9d1129`): the exit of a background job is written into the `command_exit` of its start row, in either order of the row and the end (`src/usage/job_ends.rs`); a job that ends after the server stopped, or one killed by a signal, stays NULL. **Checked live 2026-11-22** on server build `32f32f7c8` (contains `2b9612324`): the background job `sh -c 'sleep 2; exit 3'` left `usage.db` row 416475 with `command_exit=3`; the same kind of row was empty before this build. One row shows the mechanism, not the effect on the population: the probe's `background start` count has not been re-measured, because the after-arm of `friction-probe.py --split-at '2026-11-22 21:28:27'` held only 13 rows. The two readers of the columns that do not read them yet, `analyze-usage` and the pika, are still open. The first gap is the bug `docs/boxes/quality/bugs/2026-11-22-usage-db-never-learns-how-a-background-run-command-job-ended.md`: the supervisor writes the job's exit to a job record, never to `usage.db`.

**Readers.** `command_exit` and `command_timed_out` appear only in `src/usage/`, `scripts/friction-probe.py` and one test of `run_command`; a search of `../claude-plugins` found none, so the codescout pika does not read them. The `analyze-usage` skill (`.claude/skills/analyze-usage/SKILL.md`, in this repo) does not read them; the first search skipped `.claude/` as a hidden path. The skill points to `scripts/friction-probe.py` for failing commands. The probe's `command_failures` section reads the columns and, since 2026-11-21, names the cause of each success row that has no exit (`no_exit_by_cause`: background start, `pending_ack` refusal, older build, input or output not recorded); a test in `tests/test_friction_probe.py` pins it. `status` stays `open`: rule 4 asks for a `scripts/friction-probe.py` re-measurement with the commit SHA before `fixed-verified`.

**Detail:** [run-command-timeouts-and-nonzero-exits-are-recorded-as-success.md](../../../trackers/frictions/run-command-timeouts-and-nonzero-exits-are-recorded-as-success.md)

**Index row:** | FR-2 | 2026-11-11 | high | silent-failure | run_command | open | **`run_command` timeouts and failing commands are recorded as `success`** — the probe cannot see them |

## Closed

The instrument defect is fixed. usage.db has command_exit, command_timed_out and command_held columns (src/usage/db.rs:336-338, written at :650-652). src/usage/job_ends.rs writes background exits. scripts/friction-probe.py:487-551 reads them, and tests/test_friction_probe.py pins the counts. .claude/skills/analyze-usage/SKILL.md:142 points to the probe.
