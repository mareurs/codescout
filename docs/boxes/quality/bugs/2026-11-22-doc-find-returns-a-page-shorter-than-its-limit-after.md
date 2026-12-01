---
kind: entry
status: mitigated
title: '`doc(find)` returns a page shorter than its limit after dropping rows, and the box listing reads a short page as the last one'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> mitigated codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: the semantic-path drop of a worktree twin was reproduced by a test and is now counted and named. Not established: the read-door drop was not exercised by a test (only the code path is shared); box_query was tested through page_full, not end to end with a real dropped row; the page is still not refilled, so a caller that needs full pages still gets short ones; the offset clamp of the original report (more than 100,200 rows) was not looked at.'
---

## Summary

`doc(find)` drops rows after the page is filled. On the non-semantic path it drops rows the read door refuses after the SQL `LIMIT`; in a worktree session it drops the main checkout's twins from a semantic page after `semantic_find` filled it. A page that lost a row is shorter than its `limit` for a reason the caller cannot see. The box verbs page `doc(find)` and treat a page shorter than the page size as the last one, so `box_list`, `find_entry` and `box_add` can see a silently shortened list, and `box_query` can report `has_more: false` while more entries match. A third symptom: the paging `offset` is clamped by `doc(find)`, so a box with more than 100,200 rows never ends the loop.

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

Mitigated in 09bd67b53: `doc(find)` counts the rows it drops after the page is filled (the main twin of a worktree shadow, a row the read door refuses) and says so in `hints.dropped_after_page` with a hint (silent at zero), on both paths; `box_query` takes the page-full test from `items + dropped_after_page >= room` (`page_full` in `src/memory/intent/boxes.rs`). The page is not refilled and the filters are not moved before the cut, so the page is still shorter than `limit`; it now says why. Earlier state, 2026-11-22 at `50cb31aec`, read from the code and not run: symptoms (a) and (c) no longer apply to the box verbs, because `live_entries` (`src/memory/intent/boxes.rs`) reads the box folder whole when no `semantic` is given, and no loop in `src` stops on `items.len() < PAGE` any more; the twins of a worktree session are left out in SQL on the non-semantic path (`9cfcb2e7d`, `355f8b0a1`). What remains is the semantic path: `semantic_find` fills the page, then `find.rs` drops the main twins (`rows.retain(!shadowed…)`) and the rows the read door refuses (`listing_refusal`), and `starvation` is computed before the drop, so no hint says the page lost rows; `box_query` then reads `items.len() >= room` after the drop as the page-full test, and can answer `has_more: false` while more entries match. It needs a semantic query in a worktree session (twins on the page) or a refused row on the page. A smaller fix than the two layers below: `doc(find)` counts the rows it drops after the fill and says so in a hint (for example `dropped_after_page`, as `cap_suppressed` does), and `box_query` takes `has_more` from `items.len() + dropped >= room`. The hint changes the agent-facing surface of `doc(find)`, whose budget tests may ask for room. The original design follows. Two layers. In `doc(find)`: apply the refusal and the twin exclusion before the page is cut (in SQL or by refilling the page), or report the number of rows dropped after the cut (`dropped_after_page`) so that a caller can tell. In the box verbs: do not stop a listing on `items.len() < PAGE`; stop when `doc(find)` says the page was the last (a count, or a `has_more`), and refuse or say when the offset clamp bites. The related bug `docs/boxes/quality/bugs/2026-11-22-doc-find-with-semantic-tells-the-caller-that-a-short-page-is.md` is the same page-length blindness on the semantic path.

## Tests added

`a_semantic_page_that_dropped_a_row_after_it_was_filled_says_how_many` and `a_semantic_page_that_dropped_nothing_carries_no_dropped_after_page` in `src/librarian/tools/find.rs` (a worktree session, a main twin and its shadow both ranked; the first red before the change, on the missing hint), `a_page_that_lost_rows_after_it_was_filled_counts_as_full` in `src/memory/intent/boxes.rs` (red before, on the old page-full test). Three mutations (hint removed, dropped rows ignored by `page_full`, count forced to zero) were each killed. The whole lean lib suite passed (12040). Not tested: a row the read door refuses as the dropped row; `box_query` end to end with a dropped row.

## Workarounds

For a box that looks short, list with the non-semantic `doc(find)` and a `rel_path` filter and a `limit` below 200, or read the folder with `tree`. In a worktree session, use a pinned call to the main checkout for box reads.

## Fix provenance

- **SHA:** 09bd67b53 (experiments)
- **patch-id:** 650c6f1256b0ada574fa527af9fe8f79c86c91f2

## Resume

Only the semantic path remains (see Fix). Write one test in `src/librarian/tools/find.rs` with a worktree context and an embedder (`wt_ctx` and `mk_ctx_with_embedder` exist separately in its tests): a semantic page of `limit` rows that holds a main twin comes back with `limit - 1` rows and no hint, then add the hint and the `has_more` change. The older list: write a test per symptom in `src/librarian/tools/find.rs` (a catalog of 201 rows with one refused row: the page holds 200, or the answer says one row was dropped) and in `src/memory/intent/boxes.rs` (a box of 201 entries with one refused: `list` shows 201), then fix `doc(find)` first.

## References

- `src/librarian/tools/find.rs`, `src/memory/intent/boxes.rs`, `src/librarian/read_door.rs`
- `docs/trackers/issue-clusters/IC-13-capped-result-presented-as-complete.md`
- `docs/issues/archive/2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session.md` (the same overlay arithmetic for the hint counts)
- `docs/issues/archive/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`

## Closed

Mitigated in 09bd67b53: the page now says how many rows it dropped after filling; the page is not refilled.
