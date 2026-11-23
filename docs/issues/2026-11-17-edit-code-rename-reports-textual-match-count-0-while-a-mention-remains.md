---
id: '683421ffeaec4e88'
kind: bug
status: fixed
title: 'BUG: edit_code rename reports textual_match_count 0 while a mention of the old name remains in an edited file'
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
- albert-feedback
- edit_code
closed: 2026-11-17
opened: 2026-11-17
severity: medium
---

# BUG: edit_code rename reports textual_match_count 0 while a mention of the old name remains in an edited file

## Summary

After `edit_code(action="rename")` the reply carries `textual_matches: []`, `textual_match_count: 0` and `sweep_skipped: false`, but a comment with the old name remains in a file the rename itself edited. The reply reads as "nothing else mentions the old name". Reported by Albert (finding A-008, batch `albert-feedback-2026-11-part2`).

## Class fit

The sweep is meant to find every textual mention of the old name. Its selector appears to exclude the files that the rename already edited, so the zero names a narrower set than the population it claims to search.

## Symptom (Effect)

Python fixture `tests/fixtures/python-library`. A comment `# duty_multiplier returns the flat rate` was added inside the function, then:

```
edit_code(action="rename", symbol="duty_multiplier", path="library/pricing/duties.py", new_name="duty_factor", workspace=<fixture root>)
-> {"status":"ok", "files_changed":2, "total_edits":2, "textual_matches":[], "textual_match_count":0,
    "textual_matches_shown":0, "textual_files_total":0, "sweep_skipped":false, …}

grep afterwards:
duties.py:4:  def duty_factor() -> float:
duties.py:6:      # duty_multiplier returns the flat rate
__init__.py:9: from library.pricing.duties import duty_factor as apply_duty
```

## Reproduction

1/1 on build `325a43f86` (2026-11-17), fixture restored with `git checkout`. Albert: 1/1 on `afac1bb72`; a subagent saw the same with a docstring and a string.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not read.

## Evidence

- The call and the `grep` above, 2026-11-17.
- Related: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md` (fixed; introduced the sweep) and `docs/issues/2026-11-07-references-and-rename-textual-matches-rewrite-a-backslash-in-a-file-name.md` (open; same sweep, a path bug). The rule for a zero: `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`.

## Hypotheses tried

None.

## Workarounds

Run `grep` for the old name after a rename.

## Resume

Fixed by `7eab3a15d`. See Fix.

## Fix

The cause was what Albert guessed: `text_sweep` skips the files the language server edited. After the writes, `do_rename` (`src/tools/symbol/edit_code.rs`) now also calls the new `text_sweep_in_files` (`src/symbol/edit.rs`) on exactly those files and adds what it finds to `textual_matches`, `textual_match_count` and `textual_files_total`. These matches are kept out of the under-reach test (`rename_under_reached`, `uncovered_source_files`): a leftover in a file the rename did reach is not evidence of a missed caller. `text_sweep` and the new function share one file scanner (`scan_file_for_matches`).

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

Two tests in `src/tools/symbol/tests.rs`: `the_sweep_of_named_files_finds_what_a_rename_left_in_an_edited_file` (failed against the stub, measured 2026-11-17) and the control `the_sweep_of_named_files_is_empty_when_the_old_name_is_gone`. The existing `text_sweep` tests still pass.

## Verified live

2026-11-17 on server build `60382d8d6`, Python fixture (restored afterwards): after a comment `# duty_multiplier returns the flat rate` was added in `duties.py`, `edit_code(action="rename", symbol="duty_multiplier", new_name="duty_factor")` answered `textual_match_count: 1` with `library/pricing/duties.py` line 6 and the preview of the comment. `status` stayed `ok`, because a leftover in an edited file does not count as an under-reach.

## References

- Ledger entry `2026-11-17-edit-code-rename-reports-textual-match-count-0-while-a` in `docs/trackers/ledgers/albert-feedback/`.
