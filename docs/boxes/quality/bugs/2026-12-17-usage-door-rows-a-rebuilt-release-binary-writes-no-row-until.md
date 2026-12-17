---
kind: entry
status: fixed
title: 'usage door rows: a rebuilt release binary writes no row until a server of the same build opens usage.db (81 minutes, 73 rows on 2026-12-04)'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 open -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: med
status_since: 2026-12-17
---

## Summary

`codescout box` and `codescout call doc` (the door) write their `usage.db` row with the INSERT of their own build and never migrate the schema (`usage::db::open_db_door`). When `target/release/codescout` is rebuilt with a new column in that INSERT, and no MCP server of the new build has opened `usage.db` yet, every door call of every session on the machine loses its row until one server of the new build starts. The call itself works; the only trace is a WARN on stderr and one line in `usage-dropped-rows.log`.

## Symptom (Effect)

2026-12-04, local time +02:00, log clock UTC. Every door row between 12:16:29 and 13:38:16 UTC is missing from `usage.db`: door rows per 10-minute bucket are 5 (12:10), then 0 for every bucket from 12:20 to 13:20, while the server wrote 34 to 151 rows in each of those buckets. The dropped-rows log holds 73 lines in the window, each with a different pid, one build (`82f8f1fa2+dirty`, later `0339af92a`), `wait_ms` 0 and the text `table tool_calls has no column named completeness_cause: Error code 1: SQL logic error`. The first of them is `2026-12-04 12:16:58.696 call:doc 3375765`.

## Reproduction

Deterministic, no timing. In `src/usage/door.rs` tests (throwaway probe, run once on `174e20b94`, then deleted): `let dir = fixture();` (a database that `open_db` made), `ALTER TABLE tool_calls DROP COLUMN completeness_cause;` on `.codescout/usage.db`, then `record_call(&project_at(dir.path()), "doc", &json!({}), "2026-12-04 12:23:36.000", 1, None, &Ok(json!({})))`. Observed:

- the call returns `Err`: `table tool_calls has no column named completeness_cause: Error code 1: SQL logic error`;
- `count_rows` is 0;
- `usage-dropped-rows.log` gets one line of 7 fields with `wait_ms` 0, the same shape as the production lines;
- after `drop(db::open_db(dir.path()).unwrap())` the same call writes one row.

## Root cause

Verified at three independent places, not inferred.

1. **The binary.** `codescout` on PATH is `~/.cargo/bin/codescout`, a link to `<main checkout>/target/release/codescout`, so every session of the machine uses the one release binary. Session `ddccdd88` listed it at 13:24 UTC: `target/release/codescout` modified `2026-12-04 14:16:29 +0200` (12:16:29 UTC), two minutes after it committed `82f8f1fa2` (12:14:49 UTC), whose parent `6084c4086` (09:47 UTC) added `completeness_cause` to `insert_record` and to the migration list in `open_db`.
2. **The loss.** Session `5f8d3884` printed at 12:23:36 UTC: `WARN codescout::cli::boxes: the usage record of this run was not written: table tool_calls has no column named completeness_cause`. Session `ddccdd88` wrote at 13:24 UTC that `usage.db` had 284,546 rows and no such column, and that the migration runs only when a server of the new build opens the file.
3. **The end.** Session `ddccdd88` ran `/mcp` at 13:38:08 UTC. Its new server answered a `symbols` call at 13:38:16; that is the first row with a non-null `completeness_cause` (`2026-12-04 13:38:16.930`, build `0339af92a`), and door rows are back in the 13:40 bucket. `open_db` ran its `ALTER TABLE ... ADD COLUMN` loop then.

The code says so: `open_db_door` runs "no schema work" and its doc lists "a database whose schema is older than `insert_record`'s statement (never opened by a current server) takes no row" as an accepted cost; `door.rs` repeats it. No test pins that cost, and nothing measured its size until now.

## Environment

Linux, one shared `usage.db` for the main checkout and its worktrees, one `target/release/codescout` for all sessions, several MCP servers started days earlier on older binaries.

## Hypotheses tried

1. **The 73 lines are lock drops (the 250 ms cap of the door).** Rejected: `wait_ms` is 0 and the error is `SQL logic error`, not `database is locked`. All 73 lines of 2026-12-04 carry the column text.
2. **A server of the new build was running earlier and the migration was delayed.** Rejected: the first non-null `completeness_cause` is 13:38:16, the file had no such column at 13:24 by the session's own query.

## Not shown

Who ran the rebuild at 12:16:29 UTC: none of the five transcripts of that day that touch this repository holds an `rb.sh` or `cargo` release call in 12:00 to 12:20 UTC, so it was another session, a script, or a terminal. How often it recurs: every column added to the INSERT does this once per rebuild; `open_db` lists six columns added after the first schema.

## Fix

Not started. Options, not chosen (all keep a lean door in the normal case):
- on an `Err` whose text says `no column named`, the door runs the column loop of `open_db` (a metadata-only `ALTER TABLE ADD COLUMN` per missing column) and retries once;
- the door refuses to write and says on stderr which build must open the file first (today the WARN names the missing column but not the way out);
- `rb.sh` opens `usage.db` with the new binary after the build, so the file is migrated at the moment the binary changes.

## Resume

Decide which option. Whichever is chosen: a test at the door level (drop the newest column, call `record_call`, assert the outcome) and a line in `open_db_door`'s doc that says the cost is no longer accepted. Note: a related entry closed 2026-12-17 ([[2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage]]) counted these 73 lines as door lock drops; they are not.

## Closed

Fixed by e7830c59b and 6c969a3f7 (merged fa4b7866c, not pushed). Decision: option 1, given by the operator.

`usage::door::with_schema_repair` wraps both writers (`record_call`, `record_native`). When the write fails with `db::is_old_schema_error` (text ` has no column named `), it opens the file once through the new `db::open_db_waiting` (the server's own migration; a lock waited for at most 1 s, `REPAIR_WAIT`, not the server's 5 s) and writes again. Any other failure returns unchanged. A repair that fails is not reported: the second write names what is still wrong.

Tests (red first): `a_door_call_on_a_database_one_column_behind_repairs_it_and_writes_its_row`, `a_native_row_on_a_database_one_column_behind_repairs_it_and_writes_its_row` (both failed on HEAD), `a_database_behind_and_locked_drops_the_row_after_a_short_wait` (a guard: it passed before and bounds the wait), `only_a_missing_column_is_an_old_schema_error`. `an_older_schema_is_returned_as_an_error_and_writes_nothing` (b42b78ebb) pinned the old cost and is rewritten as `an_older_schema_is_repaired_and_the_row_is_written` with `client_name`, a column that is not the newest. Mutations caught: no repair call, no retry, a 5 s wait, any error repairs, a lock text repairs, the native writer repairing the wrong root.

Gate: FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0, Python 3480 passed.

Verified end to end 2026-12-17 on the release binary built by ./scripts/rb.sh (git_sha 115266ee9, clean): a temporary git repository whose .codescout/usage.db had the 7 columns of the first schema and no row. One `codescout box help` exited 0, printed no usage warning, and left 34 columns and one row (`call:box`, `success`, client `door`), and no usage-dropped-rows.log. Not shown: a file with a lock held by a real server at that moment. Who rebuilt the release binary at 12:16:29 UTC on 2026-12-04 is still unknown. The server path is unchanged: a server that finds a file behind still migrates it in `open_db`.
