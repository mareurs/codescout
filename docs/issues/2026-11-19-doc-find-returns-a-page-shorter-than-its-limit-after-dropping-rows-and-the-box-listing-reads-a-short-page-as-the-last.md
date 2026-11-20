---
id: fdff0b28fd6c0ed2
kind: bug
status: open
title: '`doc(find)` returns a page shorter than its limit after dropping rows, and the box listing reads a short page as the last one'
owners:
- marius
tags:
- cluster/capped-result-presented-as-complete
opened: 2026-11-19
severity: low
unverified: 'Not established: everything in Symptom is read from the code and was not run (no short page was produced); whether a stale refused row exists in any real catalog (the code comment names a window before a reindex clears it); whether the `box_query` page can be full of main twins in a worktree session (box writes are refused there, reads are allowed); the claim that the loop in (c) does not end follows from the clamp and the `items.len() < PAGE` condition, not from a run. No fix exists, so there is no regression test.'
---

# BUG: `doc(find)` returns a page shorter than its limit after dropping rows, and the box listing reads a short page as the last one

## Summary

`doc(find)` drops rows after the page is filled. On the non-semantic path it drops rows the read door refuses after the SQL `LIMIT`; in a worktree session it drops the main checkout's twins from a semantic page after `semantic_find` filled it. A page that lost a row is shorter than its `limit` for a reason the caller cannot see. The box verbs page `doc(find)` and treat a page shorter than the page size as the last one, so `box_list`, `find_entry` and `box_add` can see a silently shortened list, and `box_query` can report `has_more: false` while more entries match. A third symptom: the paging `offset` is clamped by `doc(find)`, so a box with more than 100,200 rows never ends the loop.

## Class fit

The page a caller receives is shorter than its limit, and the response does not say that rows were removed after the page was cut, so the caller reads the short page as the end of the data. That is the trait of this class: a result limited by a cap or a page returned without a marker the caller can see. It differs from the class's other members in that the page is cut by `LIMIT` and then shortened by a filter in the tool, so the loss is made by two stages that do not know of each other, not by one cap.

## Symptom (Effect)

None observed; all three symptoms are read from the code. Expected when each condition holds:

- (a) a 200-row page that loses one refused row returns 199 rows; `live_entries` stops because `items.len() < PAGE`, and `box_list`, `find_entry` and `box_add` miss every entry past that page. The condition is a catalogued row whose file the read door refuses and which still carries values from that file (an older catalog's outward link before a reindex).
- (b) in a linked worktree session, a full semantic page of which some rows are main twins comes back shorter after the twins are dropped; `box_query` (`page_full = items.len() >= room`) reports `has_more: false` while more entries exist.
- (c) with more than 100,200 rows in a box folder, `box_list` never reaches a page shorter than 200: `doc(find)` clamps `offset` to 100,000, so the loop asks for the same full page for ever. Unrealistic; low.

## Reproduction

Not reproduced by the filer. Starts: (a) catalogue 201 rows under one folder, make one carry an outward-link value that the read door refuses (see `listing_refusal`), and call `memory(action="list", box=...)` or `doc(find)` with `limit` 200; (b) a worktree session with more matching shadowed twins than fit a page; (c) not worth reproducing.

## Environment

Branch `feat/memory-intent-core-20261119` at `502a45131`, 2026-11-19; read only.

## Root cause

Re-read by the filer on 2026-11-19:

- (a) The non-semantic page is cut in SQL: `find(&cat, &FindOpts { filter, limit, offset }, cutoff_ms)` (`src/librarian/tools/find.rs:1043-1056`). After it, `rows.retain(|it| crate::librarian::read_door::listing_refusal(&door, &it.row).is_none())` (`:1103`) removes refused rows. The comment above it (about `:1095-1102`) says the row is "DROPPED, not just masked" and names the accepted window; it does not mention the page length.
- (b) In a worktree session the non-semantic path excludes the twins in SQL (`excluding_shadowed_twins`, `:1049-1052`); the semantic page does not, and `rows.retain(|it| !shadowed.contains(...))` (`:1089`) removes the main twins afterwards, with the comment that it is "a no-op on the non-semantic path ... the semantic page is ranked chunks and still needs it" (`:1086-1088`). The semantic page was filled by `semantic_find` before this.
- The box verbs: `PAGE` is 200 (`src/memory/intent/boxes.rs:114`). `live_entries` (`:226-293`) advances `offset += items.len()` (`:286`) and ends the non-semantic loop on `items.len() < PAGE` (`:290`); for a semantic page it returns `(entries, items.len() >= room)` (`:288`), which `box_query` turns into `has_more` (`:443-444`). Both compare the count of items after `doc(find)` dropped rows.
- (c) `MAX_OFFSET` is 100,000 (`src/librarian/tools/find.rs:14`) and `let offset = a.offset.min(MAX_OFFSET)` (`:770`). A caller whose `offset` passes it receives the page at 100,000 again.

## Evidence

The code lines above. The three symptoms were derived from them; none was run.

## Hypotheses tried

None beyond reading. Source: whole-branch review of `feat/memory-intent-core-20261119`, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored). Pre-existing in `doc(find)`; the box verbs of the branch page through it and inherit it.

## Fix

Not started. Two layers. In `doc(find)`: apply the refusal and the twin exclusion before the page is cut (in SQL or by refilling the page), or report the number of rows dropped after the cut (`dropped_after_page`) so that a caller can tell. In the box verbs: do not stop a listing on `items.len() < PAGE`; stop when `doc(find)` says the page was the last (a count, or a `has_more`), and refuse or say when the offset clamp bites. The related bug `docs/issues/2026-11-19-doc-find-with-semantic-says-every-matching-artifact-is-listed-when-the-knn-candidate-cap-was-reached.md` is the same page-length blindness on the semantic path.

## Tests added

None. The bug is open.

## Workarounds

For a box that looks short, list with the non-semantic `doc(find)` and a `rel_path` filter and a `limit` below 200, or read the folder with `tree`. In a worktree session, use a pinned call to the main checkout for box reads.

## Resume

Write a test per symptom in `src/librarian/tools/find.rs` (a catalog of 201 rows with one refused row: the page holds 200, or the answer says one row was dropped) and in `src/memory/intent/boxes.rs` (a box of 201 entries with one refused: `list` shows 201), then fix `doc(find)` first.

## References

- `src/librarian/tools/find.rs`, `src/memory/intent/boxes.rs`, `src/librarian/read_door.rs`
- `docs/trackers/issue-clusters/IC-13-capped-result-presented-as-complete.md`
- `docs/issues/2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session.md` (the same overlay arithmetic for the hint counts)
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
