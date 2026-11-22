---
kind: entry
status: fixed
title: the frictions loop guard leaves out the call:box rows of the box only, so a failed doc.create inside note is attached to the next note
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: the call:doc row names the collection in input_json, read from usage.db rows of earlier creates. Not produced: a real failing create inside note.'
---

## Summary
`OWN_BOX_ROWS` in `.codescout/scripts/frictions/note.py` is meant to keep the box's own failures out of the evidence that `note` and `recent` attach. It matches `call:box` rows with key `frictions` and nothing else. `note` creates its entry through `codescout.doc.create`, which writes a `call:doc` row. If that create fails, the `call:doc` error row passes the guard, and the next `note` attaches it.

## Symptom (Effect)
A `call:doc` row with `outcome != 'success'` made by `note` itself appears in `failed_rows` and in `recent.window_rows` as a failure of the operator's session.

## Reproduction
Not yet reproducible on demand — best lead: make `codescout.doc.create` fail inside `note` (for example a refused `rel_path`), run `codescout box frictions note` again, and read the attached rows. Read from code at `ac236872e`: `.codescout/scripts/frictions/note.py:51` (`OWN_BOX_ROWS`), `:350` (`codescout.doc.create`), `:130` (`failed_rows` uses the guard).

## Environment
experiments at `ac236872e`, Linux, `codescout box frictions`.

## Root cause

`OWN_BOX_ROWS` in `.codescout/scripts/frictions/note.py` matched `call:box` rows with key `frictions` and no `call:doc` row. `note` creates its entry through `codescout.doc.create`; the door writes a `call:doc` row whose `input_json` names `"collection": "frictions"` (read from `usage.db` rows of earlier creates). The test with a `call:doc` row of that collection showed it attached: 4 rows instead of 3.

## Evidence
Code citations above.

## Hypotheses tried
1. **Hypothesis:** `recent.py` is safe because it only reads. **Test:** read `recent.py:62`; it applies `note.OWN_BOX_ROWS` to its window. **Verdict:** `recent` writes no `call:doc` row, but it reads rows that an earlier failed `note` wrote, so it shows them.

## Fix

`OWN_BOX_ROWS` has a second clause that leaves out `call:doc` rows whose `$.collection` is `frictions`. `recent.py` reads the same constant, so it leaves them out too.

## Tests added

`test_a_failed_create_into_the_frictions_collection_is_not_evidence` in `tests/test_box_frictions_note.py`. A mutation that renames the tool in the new clause fails it. `recent.py` has no test of its own for this clause; it shares the constant.

## Workarounds
None needed for normal use; a failed create is rare.

## Resume

none. A real failing create inside `note` was not produced; the test models the row on the shape read from `usage.db`.

## References
`.codescout/scripts/frictions/note.py`, `.codescout/scripts/frictions/recent.py`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 4).

## Fix provenance

- **SHA:** `ff62cbc6a` (`experiments`)
- **patch-id:** `39b0a9d25225c8bdc513bbcb1528a48c986c62b3`
