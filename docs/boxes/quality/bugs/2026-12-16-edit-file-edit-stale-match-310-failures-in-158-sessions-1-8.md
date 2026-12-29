---
kind: entry
status: open
title: 'edit_file edit_stale_match: 310 failures in 158 sessions (1.8% of edit_file calls); the old_string is an inexact copy (whitespace or small slips), no external writer found'
anchors:
- src/tools/edit_file/mod.rs sha256:177c6ce8301856f5248b0acbe3bc3827450e57f80f17cc8e34a62167f3ac80c2
created: 2026-12-16
entry_kind: bug
log:
- '2026-12-16 open created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 edited:unverified codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 edited:related codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 edited:unverified codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 edited:unverified codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 edited:title codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
related:
- '2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the'
severity: low
status_since: 2026-12-16
unverified: whether the 3 batch whitespace-only rows that differ in line count are recovered by the batch recovery; the 19 changed-text rows on paths outside the repo were not tested; uncommitted work of other sessions is not in git, so the 120 rows with no matching revision are an upper bound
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

**3. How do agents recover?** (`stale_retry.py`.) 275 of 310 rows (88.7%) are followed by a successful edit of the same file within 10 minutes; in 238 of those no `read_file` came first. Against the failing `old_string`, the retry is identical in 73 rows, similar in 69, different only in whitespace in 52, a different edit in 39, a shorter piece in 22, a longer one in 4, an `edit_code` call in 13, not comparable in 3. **Re-run with the failing edit (2026-12-17, `stale_retry_failing_edit.py`, 313 stale rows).** `stale_retry.py` compared only the first `old_string` of each call (`fo[0]` against `so[0]`), so for a batch whose failing edit is not the first, "identical" and "similar" described an edit that passed. The new script takes the failing edit from the index in the error and matches it against the best-matching `old_string` of the retry. 262 rows were compared (35 were not recovered by an edit of the file within 10 minutes, 13 by `edit_code`, 3 had no `old_string`). In 77 of the 262 the failing edit is a later one. Batch calls (157 rows), failing edit against the old first-edit result: identical 3 (was 74), whitespace only 82 (was 43), similar 38 (18), different text 27 (14), shorter piece 6 (6), longer 1 (2). Single calls (105 rows) barely move: identical 1, whitespace only 9, similar 52, different text 25, shorter piece 16, longer 2. So the "identical" group (75 of 262 before) was almost all the first-edit artifact: 4 remain. The whitespace-only batch rows are 79 leading indentation and 3 different line count. The 79 are the case the batch recovery of `6c372e063` handles, about half of the 157 compared batch rows; **The 3 line-count rows were tested 2026-12-17** (a throwaway test per row shape, a small file with the same shape, not the original text; the worktree is removed): row 1 (`old_string` with extra leading spaces and a trailing newline) is recovered as `whitespace-normalized match` and re-indented to the file; row 2 (the file has 4 blank lines, `old_string` has 3) and row 3 (`old_string` has one blank line that the file does not have) are not recovered. The finder compares trimmed lines one for one, so a different line count cannot match; only one trailing newline is forgiven. The batch recovery therefore covers 80 of the 82 whitespace-only batch rows by this count and misses 2. A blank-line rule is not worth building (about 3 rows in 16,886 `edit_file` calls in 30 days); the near-miss design would cover them. The retry changes the text in the rest (similar 90, different 52, shorter 22 over both modes); whether the agent copied text that was never in the file is still open. The numbers shift by one or two rows between runs, because the live database gains rows.

**Did the agent copy text that was never in the file? (2026-12-17, `copied_text.py`.)** The population is the 167 rows whose retry changed the failing edit beyond whitespace; 19 are paths outside the repo, so 148 were tested. Git is the record of the file (`git log --all -S` and the last commit of the path before the failure). By that record, the failing `old_string` was in the last commit before the failure in 9 rows, was text the session itself had written earlier in 13, appears only in a later revision in 4, only in an earlier one in 2, and in no revision and no session write in 120. The 120 are an upper bound on "never in the file": uncommitted work of other sessions is not in git, and a text that is one character off is in no revision either. A character-level comparison of the failing text with the text the retry matched (all 148) separates them: 37 differ by one or two small edits (a missing `(` or backtick, `mut `, `//!` for `///`, `\n` for `\\n`), 61 share part of the text, 50 are largely other text. In the first 14 rows of the middle band the retry trims a longer `old_string` to a shorter anchor, rewords prose, or drops doubled backslashes. No row shows made-up text that I could prove. The data supports "the agent reconstructed the text from memory with small errors, or changed its mind about the anchor", not "the agent invented text". The refusal already prints the nearest content with its line numbers (`Nearest content at lines …`); 238 of 275 recoveries came without a `read_file`, so that hint works. A near-miss auto-apply (ratio >= 0.95) would repair the first group, but a one-character difference has no single correct reading when the nearest region is not unique; it is a decision for the owner, not a fix.

**Would a merge of the agent's change have written what the retry wrote? (2026-12-17, `near_miss_merge.py`, output `near_miss_merge.out`.)** Population: the 37 rows whose failing text is at least 0.9 similar to the text the retry matched (27 at 0.95 or more); 33 and 27 of them keep the line count. A 3-way merge on characters (base: the failing `old_string`; ours: its `new_string`; theirs: the text the retry matched) is clean in 20 of the 37 and conflicts in 17; 18 of the 20 keep the line count. Against the `new_string` of the retry's best-matching edit, the strict merge reproduces 14 of 18 (11 of 14 at 0.95 or more). Three heuristics, added one after the other: **H1** on a conflict the agent's change wins over a slip that touches it (applies to every row: 21 of 33 match, 18 of 27 at 0.95 or more); **H2** a same-length swap in a line's opening marker (`//!` for `///`) is applied to the lines the agent added (22 of 33, 19 of 27); **H3** if the slips only change the length of backslash runs, the runs of `new_string` get the same lengths (23 of 33, 20 of 27). Of the 7 rows at 0.95 or more that still differ, 4 (387900, 479645, 511772, 479237) are rows where the retry rewrote the agent's `new_string`, so the heuristic wrote what the first attempt asked (read by hand, not computed); 3 are misses: 505511 (escape level and text change together), 570818 (indentation inside string literals), 454273 (the merge keeps a typo of the file that the retry fixed). Limits: the file text is the retry's matched text; window uniqueness is checked only against the last commit (the second-best window is within 0.05 of the best in 2 of 10 rows, 1 of 9 at 0.95 or more); one 30-day window; the counts move by a row or two between runs. The slips of 35 of the 37 rows are one or two edits, not all 37.

**4. Two groups stand out.** (`stale_deep.py`.)
- *Whitespace only (53 rows).* 47 differ in leading indentation, 5 in line count, 1 in spacing inside a line. 43 of the 47 are batch `edits[]` calls and 42 are `.rs` files. The batch path has no whitespace-normalized fallback: see `2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the`. Batch calls fail in 3.91% of calls (167 of 4,267) and single calls in 1.13% (143 of 12,615).
- *The same `old_string` succeeds on the next try: an artifact of the comparison (corrected 2026-12-17).* `stale_deep.py` compared only the FIRST `old_string` of each call. A batch aborts on the one edit that misses (`edit[5]: old_string not found … Batch aborted`), so the first edit of the retry is identical even when the edit that failed was changed. `cause46_failing_edit.py` compares the edit the error names. Of the 48 pairs where the next call of the session is a successful retry of the same file with the same first `old_string` (the 46 of 2026-12-16 plus two new rows), 46 failed at an index above 0 and 2 at index 0. The failing edit was changed in 18, differed by whitespace only in 29, and in 1 the `old_string` was kept while the `heading` changed (a markdown `edits[0]` with heading `"^"`, retried with the real title). So every one of the 48 retries changed something. All 48 are batch calls, with no write between and no external writer needed. The 29 whitespace-only rows are the group that the batch recovery of `6c372e063` now handles. The other 28 of the original 76 (calls came between) used the same first-`old_string` comparison; the re-run below covers them.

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

1. Closed 2026-12-17: the 46 identical-`old_string` retries are not identical (see the corrected bullet above). No external writer is needed. Do not search the reflog or hook logs for them.
2. Closed 2026-12-17: the retries that changed the text were compared with the file record (see the copied-text paragraph above). **Decided 2026-12-29 (the operator, through a delegate): the auto-apply is not built.** The question was: whether a unique near-miss (ratio >= 0.95, 37 of 148) should be applied with a note, as the ADR on one correct reading allows only when the reading is unique. **Recommendation (2026-12-18, not a decision): do not build the auto-apply.** Reasons, with the figures above. (1) A silent wrong write costs more than a refusal: a refusal costs one more call, and nobody sees a wrong write. (2) The reading is not unique: the second-best window is within 0.05 of the best in 2 of 10 rows. (3) The repair needs a merge engine, not a threshold: the strict merge reproduces 14 of 18 clean rows (11 of 14 at >= 0.95), and 20 of 27 at >= 0.95 only after the heuristics H1-H3; of the 7 that still differ, 4 are rows where the retry rewrote the agent's new_string and 3 are real misses (about 11%). (4) The gain is small: 1.8% of edit_file calls fail this way, 275 of 310 (88.7%) recover by themselves within 10 minutes, and the refusal already prints the nearest content. (5) The case is narrow: 37 of 148 tested rows are >= 0.9 similar, 27 at >= 0.95, in 30 days. Limits: window uniqueness was checked only against the last commit, one 30-day window, counts move by a row or two between runs. The entry stays open for the owner's decision.
3. Closed 2026-12-17: the 3 line-count rows of the whitespace-only batch group (see the re-run paragraph): 1 recovered, 2 not. No change planned.
4. Re-run the four scripts after the batch fix lands. The expected result is a batch rate near the single rate (about 1%).
