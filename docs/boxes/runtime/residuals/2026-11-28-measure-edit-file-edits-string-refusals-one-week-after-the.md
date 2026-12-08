---
kind: entry
status: done
title: 'Measure edit_file edits-string refusals one week after the 9f912bdd9 binary runs: expect the collapsed-colon family at 0'
closed: 2026-12-08
created: 2026-11-28
direction: box
entry_kind: residual
log:
- '2026-11-28 blocked created codescout:74b857c4-d809-420d-b1d1-0a30928138a6'
- '2026-12-08 blocked -> done codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
source: docs/boxes/quality/frictions/2026-11-28-edit-file-edits-arrives-as-a-string-whose-first-key-lost-its.md
status_since: 2026-12-08
---

`9f912bdd9` (patch-id commit; first written as `6c399a314`) makes `edit_file` read an `edits` string whose `": "` after `old_string` and `new_string` became `>`, and run it. The repair is silent, like `offset` and `limit`; whether to add a note is open.

**Day 0 found (2026-11-28):** `target/release/codescout` was built at 12:45:41 (+0200), after the commit (12:12:14 +0200). Checked by behaviour: `edit_file` with `edits` = `[{"new_string">ALPHA", "old_string">alpha"}]` on a scratchpad file applied the edit. A session that started before 12:45 or has not run `/mcp` since still runs the old code. Count rows from 2026-11-28 12:45 on. `revisit_by` 2026-12-05 is 7 days from the merge.

**Baseline.** 37 refusals `edits could not be read as an array of edit objects` in 20 days (2026-11-09 to 2026-11-28), 26 sessions; 23 of the 37 stored `edits` strings parse after the repair rule (checked offline on `input_json`), 14 have other damage and stay refused.

**What to measure.** Count with `sqlite3` on each project's `.codescout/usage.db`: `tool_name='edit_file'`, `error_msg LIKE 'edits could not be read%'`, `called_at` after day 0. Then split by the shape of `json_extract(input_json,'$.edits')`: starts with `[{"new_string">` or `[{"old_string">` (expect only rows that still hold other damage, so the rest of the string fails after the repair) or another shape. A damaged string that parses after the rule and still shows up here means a path the repair misses, or an old binary: check the session start. Two numbers: refusals after day 0 (expect about 14 of 37, so 40% of the old rate), and how many of them carry the `>` shape and parse after the rule (expect 0). `scripts/friction-probe.py` has no family for this message.

**What it cannot see.** A model that now succeeds does not leave a row, so the repaired calls are invisible: the drop is the only signal, and the baseline is 20 days of one project. All 37 baseline rows had an `input_json`. A row from a server started without `--debug` has none and cannot be split by shape: count the rows with an empty `input_json` and say so. Native `Edit` calls are not recorded.

**What closes it.** File the numbers as a `measurement` entry and close this one `done`. If the client stops damaging the string, the repair is dead code: remove it then.

## Closed

Measured 2026-12-08, numbers in [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]]: 6 refusals after day 0, all in the collapsed shape, on builds that contain the fix. A new residual holds the open question.
