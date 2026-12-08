---
kind: entry
status: done
title: 'Measure read_file end_line-alone refusals one week after the e5ca4843d binary runs: expect 0 rows'
closed: 2026-12-08
created: 2026-11-28
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-28 blocked created codescout:74b857c4-d809-420d-b1d1-0a30928138a6'
- '2026-12-08 blocked -> done codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
source: docs/usage-reports/2026-11-28-usage-analysis.md
status_since: 2026-12-08
---

`e5ca4843d` (the rebased commit; its SHA before the rebase was `8730d3109`) makes `read_file` read lines 1..=`end_line` when `end_line` comes with no `start_line` key (or a null one). Before it, the call was refused with `end_line provided without start_line` (on `.md`: `both start_line and end_line are required`). The repair is silent, like `offset` and `limit`: no `corrections` note. Whether to add the note is still open (operator has not answered).

**Day 0 found (2026-11-28):** `target/release/codescout` was built at 11:32:13 (+0200), after the fix reached `experiments` (`e5ca4843d`, 11:26 +0200 with the later commits). Checked by behaviour: `read_file` with `end_line=3` and no `start_line` was no longer refused. A session that started before 11:32 or has not run `/mcp` since still runs the old code. Count rows from 2026-11-28 11:32 on.

**Clock.** The fix is on `experiments` but not in any release binary yet. Day 0 is the mtime of the first `target/release/codescout` that contains `e5ca4843d` (after `./scripts/rb.sh`), and a session needs `/mcp` to load it. `revisit_by` 2026-12-05 is 7 days from the merge (2026-11-28), a date the session chose on the operator's word "after a week". If no binary was built by then, move `revisit_by` to day 0 + 7; a count taken before day 0 measures the old code.

**Baseline.** 25 refusals in 3 sessions since 2026-11-09 in the codescout project (`docs/usage-reports/2026-11-28-usage-analysis.md`, "Recoverable-error families"). Earlier: 89 (usage.db) in the 2026-10-24 report. The count is of distinct message prefixes, so it can undercount.

**What to measure.** No probe names this refusal. `scripts/friction-probe.py` files it under the `read_file` family `missing_required_param` (`src/usage/db.rs`, test at the line of `end_line provided without start_line`), which holds other messages too, so a probe number is an upper bound. Run the probe with `--split-at '<day 0, YYYY-MM-DD HH:MM:SS>'` for that bound. Then count the exact message with one `sqlite3` query on each project's `.codescout/usage.db`: rows with `tool_name='read_file'`, `outcome='recoverable_error'` and `error_msg LIKE 'end_line provided without start_line%'`, and `called_at` after day 0. Two numbers:
- refusals after day 0: expect 0. A row after day 0 means a path the repair misses (a client that sends `start_line: 0` or a non-integer, a markdown path, a buffer ref), or a session that still runs the old binary. Check the session's start time first.
- `read_file` rows after day 0 that carry `end_line` and no `start_line` and succeeded: the fix is used. Read it from `input_json`, which needs `--debug` rows (about 37% of rows have no input).

**What it cannot see.** A model that learned to send both bounds after the old refusals does not fail, so a low count does not prove the fix was needed. Sessions on the old binary dilute the count. Native `Read` calls are not recorded.

**What closes it.** File the two numbers as a `measurement` entry and close this one `done`. If the count is above 0, open a residual for each path found.

## Closed

Measured 2026-12-08, numbers in [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]]: 0 refusals of the end_line-alone shape after day 0. One refusal of a different shape (markdown with offset only) is filed as a new residual.
