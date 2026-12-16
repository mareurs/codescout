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
- '2026-12-16 edited:related codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 edited:unverified codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
related:
- '2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the'
severity: low
status_since: 2026-12-16
unverified: what changed the file in the 46 rows where the identical old_string succeeded on the very next call with no codescout write in between (an external writer is the candidate; native writes are not recorded); whether the 73 different-text retries copied text that was never in the file
---

## Summary

`edit_file` fails with `edit_stale_match` (`old_string not found`) 310 times in the 30-day window of `.codescout/usage.db`. That is 1.8% of 16,886 `edit_file` calls, across 158 sessions. It is the largest `edit_file` error family that the tool still emits (the next, `il2_structural_edit` with 471 rows, last appeared on 2026-11-26). The rate falls. A join of each failure to the earlier calls on the same file splits the 310 rows into four classes (below). Four follow-up tests then rule out a race and rule out most of the own-write reading. They isolate one cause: batch `edits[]` calls have no whitespace-normalized fallback (filed apart). 76 retries of the identical `old_string` succeeded with no recorded write in between, and that cause is open.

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
- **`own_write_after_read` (130).** The session wrote the file after its last read. The follow-up test (below) finds that the failing `old_string` quotes text from that write in at most 13 of the 104 testable rows. The class mostly reflects how often sessions edit a file twice.
- **`read_nothing_detected` (104).** The failure comes a median of 32 s after the read. In 52 rows a `run_command` ran in between, which may have reformatted or rewritten the file. In 52 rows none ran, so the likely reading is a mis-copy of the bytes (the `old_string` has edge whitespace in 78 of the 104 rows). I did not compare the `old_string` with the file text.
- **`never_read_never_written` and `own_write_no_read` (76 rows, 24.5%).** An upper bound for "never read": a read by native `Read`, `cat` or a `grep` context is not in the data.

## Follow-up tests of 2026-12-16

Four more scripts ran on the same window. They narrow the cause. Scripts attached: `stale_overlap.py`, `stale_race.py`, `stale_retry.py`, `stale_deep.py`.

**1. Does the failing `old_string` quote text that the session's own earlier edit removed?** (`stale_overlap.py`, the 130 `own_write_after_read` rows.) Of the 104 rows whose earlier write was an `edit_file`, 4 quote removed text, 9 quote added text, 89 share no line of 8 or more characters with that write, and 2 have no such line. 26 rows have an earlier `edit_code` or `create_file` write that the script cannot test. The class is mostly a base-rate effect: sessions edit a file many times after they read it. The weaker reading from the first join ("the agent edited from stale text") holds for at most 13 rows.

**2. Is it a race with a write that just ended?** (`stale_race.py`.) No. The gap between a failing call and the latest earlier write of the same file, any session, matches the gap of the 15,649 successful `edit_file` calls: 0.1 to 2 s 5.8% against 12.2%, 2 to 60 s 31.3% against 29.0%, over 60 s 43.2% against 41.4%, no earlier write 19.7% against 17.4%. No failing call overlaps a write in time.

**3. How do agents recover?** (`stale_retry.py`.) 275 of 310 rows (88.7%) are followed by a successful edit of the same file within 10 minutes; in 238 of those no `read_file` came first. Against the failing `old_string`, the retry is identical in 73 rows, similar in 69, different only in whitespace in 52, a different edit in 39, a shorter piece in 22, a longer one in 4, an `edit_code` call in 13, not comparable in 3.

**4. Two groups stand out.** (`stale_deep.py`.)
- *Whitespace only (53 rows).* 47 differ in leading indentation, 5 in line count, 1 in spacing inside a line. 43 of the 47 are batch `edits[]` calls and 42 are `.rs` files. The batch path has no whitespace-normalized fallback: see `2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the`. Batch calls fail in 3.91% of calls (167 of 4,267) and single calls in 1.13% (143 of 12,615).
- *The same `old_string` succeeds on the next try (76 rows).* Same `path` and `workspace` argument in all 76. The gap from failure to success has a median of 8 s (p90 17 s). In 46 the next call of the session is the retry. In 30 other calls came between: 22 only reads, greps or other files, 7 with a `run_command`, 3 with an own write of the same file (flags overlap). `edit_file` reads the file from disk on every call (`read_edit_target`, `src/tools/edit_file/mod.rs:871`), so there is no cache to blame. The bytes of the file changed, or something else differed, and usage.db records no codescout write that did it. An external writer (a native `Edit` or `Write`, an editor, a formatter, `git`) is the open candidate. Native writes are not in the data.

## Evidence

Weekly count (SQLite `%W`, Monday first; analysis of 2026-12-16): W46 100, W47 147, W48 32, W49 30, W50 10 (partial). Per day from 2026-11-26: 15, 25, 40, 13, then 0 to 12 per day, with 11 on 2026-12-13. The days 2026-11-26 to 2026-11-29 hold 93 of the 310 rows.

By week and class (ISO weeks, as the script prints them): W47 `own_write_after_read` 40, `read_nothing_detected` 30, `own_write_no_read` 13, `never_read_never_written` 10; W48 69, 46, 12, 18; W49 11, 11, 3, 7; W50 5, 14, 4, 7; W51 5, 3, 1, 1. The fall since W48 comes mostly from `own_write_after_read`.

By tool: `edit_file` 310, `doc` 7, `call:doc` 2. The join covers the 310 `edit_file` rows; all carry `input_json` and a session id. Immediate-repeat rate 4.4% (14 of 317 rows of the family in `scripts/friction-probe.py`): agents recover on the next call.

Related and already filed: `2026-12-13-box-edit-and-box-reaffirm-leave-no-write-attribution-so-the` (one row of this family on 2026-12-13), `2026-11-26-editing-a-file-of-a-sibling-repository-needs-approve-write` (one row), and the open friction `2026-11-10-edit-acknowledgements-do-not-confirm-what-is-now-in-the-file` (9% of successful edits are followed by a read of the same path).

## Fix

Two parts, after the follow-up tests:
- The whitespace group has its own bug and fix (batch `edits[]` gets the recovery tiers of the single path): `2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the`.
- The first join suggested that the refusal could name the session's own earlier edit. The overlap test does not support it (at most 13 of 130 rows). Do not build it.

## Tests added

None.

## Resume

1. Find what changed the file in the 46 rows where the same call succeeded on the next try and the session made no call in between. Start with the time of each failure against `git reflog`, the editor and hook logs, and native `Edit` or `Write` rows from the `codescout box at` hook (20 native rows exist). If another writer is the cause, the refusal cannot fix it; a note in the hint may help.
2. For the 73 `different text` and `similar` retries, compare the failing `old_string` with the file text at that moment (`git show <sha>:<path>`) to see whether the agent copied text that was never there.
3. Re-run the four scripts after the batch fix lands. The expected result is a batch rate near the single rate (about 1%).
