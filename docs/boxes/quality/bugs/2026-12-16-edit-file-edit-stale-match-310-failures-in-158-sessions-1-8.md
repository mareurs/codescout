---
kind: entry
status: open
title: 'edit_file edit_stale_match: 310 failures in 158 sessions (1.8% of edit_file calls), cause of the stale old_string not established'
anchors:
- src/tools/edit_file/mod.rs sha256:177c6ce8301856f5248b0acbe3bc3827450e57f80f17cc8e34a62167f3ac80c2
created: 2026-12-16
entry_kind: bug
log:
- '2026-12-16 open created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 edited:unverified codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
severity: low
status_since: 2026-12-16
unverified: whether the old_string of the 130 own_write_after_read rows overlaps the lines the earlier write changed; what the 52 read_nothing_detected rows without a run_command had wrong (a mis-copy is assumed, not shown)
---

## Summary

`edit_file` fails with `edit_stale_match` (`old_string not found`) 310 times in the 30-day window of `.codescout/usage.db`. That is 1.8% of 16,886 `edit_file` calls, across 158 sessions. It is the largest `edit_file` error family that the tool still emits (the next, `il2_structural_edit` with 471 rows, last appeared on 2026-11-26). The rate falls. A join of each failure to the earlier calls on the same file (below) splits the 310 rows into four classes. 130 of them (41.9%) follow an earlier successful write of the same file by the same session, after its last read.

## Symptom

```
old_string not found in src/cli/boxes/mod.rs — hint: No exact or whitespace-normalized match. Copy the actual bytes shown (or from read_file) and retry.
```

Variant for a Markdown section edit:

```
body_edits[0]: old_string not found in section '(preamble)'. The text must match exactly (whitespace-sensitive). I looked, and nothing scored above 0.5 similarity.
```

## Reproduction

Measured, not reproduced. `git rev-parse HEAD` at filing: `3ea16e23dc26078210642118f0225ee23fd643ae`.

```sh
sqlite3 .codescout/usage.db "SELECT date(called_at), COUNT(*) FROM tool_calls WHERE err_family='edit_stale_match' GROUP BY 1 ORDER BY 1;"
```

## Root cause

`src/tools/edit_file/mod.rs:1253` (`perform_edit`) emits the message when neither an exact nor a whitespace-normalized match exists. The join of 2026-12-16 (script attached: `stale_join.py`) classifies each of the 310 rows by what the same session did with the same file before the failure. It reads `read_file` and `symbols` calls as reads, and successful `edit_file`, `edit_code` and `create_file` calls as writes.

| Class | Rows | Share | Median time since last read |
|---|---|---|---|
| `own_write_after_read`: the session wrote the file after its last read | 130 | 41.9% | 226 s (p90 1409 s) |
| `read_nothing_detected`: a read, and no write seen by usage.db since | 104 | 33.5% | 32 s (p90 717 s) |
| `never_read_never_written` | 43 | 13.9% | none |
| `own_write_no_read`: a write, and no read | 33 | 10.6% | none |
| `other_session_wrote_after_read` | 0 | 0% | none |

What the join rules out or weakens:
- **A write by another session.** No row falls in that class. A write that usage.db does not record (an editor, `sed`, `cargo fmt`, `git checkout`) stays invisible.
- **Worktrees.** 145 of 9,086 `edit_file` calls on a worktree path failed (1.6%), against 165 of 7,801 elsewhere (2.1%).
- **Doubled escapes.** 23 of 310 rows (7.4%) hold a literal backslash followed by `n` in an `old_string`. 24 hold a literal backslash and a quote.

What the join does not settle:
- **`own_write_after_read` (130).** The session changed the file after it read it, then wrote an `old_string` from the older text. The rows do not say whether the changed lines are the lines of the new `old_string`.
- **`read_nothing_detected` (104).** The failure comes a median of 32 s after the read. In 52 rows a `run_command` ran in between, which may have reformatted or rewritten the file. In 52 rows none ran, so the likely reading is a mis-copy of the bytes (the `old_string` has edge whitespace in 78 of the 104 rows). I did not compare the `old_string` with the file text.
- **`never_read_never_written` and `own_write_no_read` (76 rows, 24.5%).** An upper bound for "never read": a read by native `Read`, `cat` or a `grep` context is not in the data.

## Evidence

Weekly count (SQLite `%W`, Monday first; analysis of 2026-12-16): W46 100, W47 147, W48 32, W49 30, W50 10 (partial). Per day from 2026-11-26: 15, 25, 40, 13, then 0 to 12 per day, with 11 on 2026-12-13. The days 2026-11-26 to 2026-11-29 hold 93 of the 310 rows.

By week and class (ISO weeks, as the script prints them): W47 `own_write_after_read` 40, `read_nothing_detected` 30, `own_write_no_read` 13, `never_read_never_written` 10; W48 69, 46, 12, 18; W49 11, 11, 3, 7; W50 5, 14, 4, 7; W51 5, 3, 1, 1. The fall since W48 comes mostly from `own_write_after_read`.

By tool: `edit_file` 310, `doc` 7, `call:doc` 2. The join covers the 310 `edit_file` rows; all carry `input_json` and a session id. Immediate-repeat rate 4.4% (14 of 317 rows of the family in `scripts/friction-probe.py`): agents recover on the next call.

Related and already filed: `2026-12-13-box-edit-and-box-reaffirm-leave-no-write-attribution-so-the` (one row of this family on 2026-12-13), `2026-11-26-editing-a-file-of-a-sibling-repository-needs-approve-write` (one row), and the open friction `2026-11-10-edit-acknowledgements-do-not-confirm-what-is-now-in-the-file` (9% of successful edits are followed by a read of the same path).

## Fix

None yet. The largest class (`own_write_after_read`) suggests the remedy belongs in what the agent knows after its own edit. The refusal could name the session's own earlier edit of the file: "this session edited the file at <time> after reading it; read it again". That costs a lookup of the session's write log per refusal. Decide after the check under Resume.

## Tests added

None.

## Resume

Compare the `old_string` of the 130 `own_write_after_read` rows with the file text at the time of the failure. For a committed file, `git show <sha>:<path>` at the nearest commit gives it. Count the rows where the `old_string` overlaps the lines that the earlier write changed. If most overlap, the agent edits from stale text and the refusal message should say so. If few overlap, look at whitespace and escapes instead.
