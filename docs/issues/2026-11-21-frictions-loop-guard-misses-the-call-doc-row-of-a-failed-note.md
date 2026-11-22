---
id: '5149938b1950de3f'
kind: bug
status: open
title: the frictions loop guard leaves out the call:box rows of the box only, so a failed doc.create inside note is attached to the next note
tags:
- cluster/guard-narrower-than-its-name
opened: 2026-11-21
owner: marius
severity: low
unverified: The call:doc row of a failed create is read from code (note.py:350), not produced by a real failing create.
---

# BUG: the frictions loop guard leaves out the call:box rows of the box only, so a failed doc.create inside note is attached to the next note

## Summary
`OWN_BOX_ROWS` in `.codescout/scripts/frictions/note.py` is meant to keep the box's own failures out of the evidence that `note` and `recent` attach. It matches `call:box` rows with key `frictions` and nothing else. `note` creates its entry through `codescout.doc.create`, which writes a `call:doc` row. If that create fails, the `call:doc` error row passes the guard, and the next `note` attaches it.

## Class fit
The guard is named for the rows of the box's own verbs, and its predicate covers one tool name (`call:box`). The box's own verbs also write `call:doc` rows (the create in `note`, the finds in `note`). The trait is the same as the class: coverage narrower than the name. It differs from other members in that the missing rows come from a second door the verb calls, not from a second input of the guarded check.

## Symptom (Effect)
A `call:doc` row with `outcome != 'success'` made by `note` itself appears in `failed_rows` and in `recent.window_rows` as a failure of the operator's session.

## Reproduction
Not yet reproducible on demand — best lead: make `codescout.doc.create` fail inside `note` (for example a refused `rel_path`), run `codescout box frictions note` again, and read the attached rows. Read from code at `ac236872e`: `.codescout/scripts/frictions/note.py:51` (`OWN_BOX_ROWS`), `:350` (`codescout.doc.create`), `:130` (`failed_rows` uses the guard).

## Environment
experiments at `ac236872e`, Linux, `codescout box frictions`.

## Root cause
Inferred from `.codescout/scripts/frictions/note.py:51-53` and `:350` — not measured with a failing create. The predicate is `NOT (tool_name = 'call:box' AND key = 'frictions')`. Rows of other door tools that the verb itself calls are not named.

## Evidence
Code citations above.

## Hypotheses tried
1. **Hypothesis:** `recent.py` is safe because it only reads. **Test:** read `recent.py:62`; it applies `note.OWN_BOX_ROWS` to its window. **Verdict:** `recent` writes no `call:doc` row, but it reads rows that an earlier failed `note` wrote, so it shows them.

## Fix
Not started. Options: leave out any row whose `cc_session_id` and time window equal a run of the box (needs the run id), or add `call:doc` rows whose input names the box's collection.

## Tests added
N/A — not fixed.

## Workarounds
None needed for normal use; a failed create is rare.

## Resume
Write a test in `tests/` or the Python suite that inserts a failed `call:doc` row with the box's collection in its input and expects `failed_rows` to leave it out; then widen `OWN_BOX_ROWS`.

## References
`.codescout/scripts/frictions/note.py`, `.codescout/scripts/frictions/recent.py`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 4).
