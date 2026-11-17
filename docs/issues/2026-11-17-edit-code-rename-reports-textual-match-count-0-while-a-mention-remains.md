---
id: '683421ffeaec4e88'
kind: bug
status: open
title: 'BUG: edit_code rename reports textual_match_count 0 while a mention of the old name remains in an edited file'
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
- albert-feedback
- edit_code
opened: 2026-11-17
severity: medium
unverified: Why the sweep misses the file was not read. That the sweep excludes already-edited files is Albert's hypothesis.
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
- Related: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md` (fixed; introduced the sweep) and `docs/issues/2026-11-07-references-and-rename-textual-matches-rewrite-a-backslash-in-a-file-name.md` (open; same sweep, a path bug). The rule for a zero: `docs/adrs/2026-08-27-negative-results-name-their-scope.md`.

## Hypotheses tried

None.

## Workarounds

Run `grep` for the old name after a rename.

## Resume

Include edited files in the sweep and list remaining mentions with line numbers. If some files are excluded, say which and why.

## References

- Ledger entry `2026-11-17-edit-code-rename-reports-textual-match-count-0-while-a` in `docs/trackers/ledgers/albert-feedback/`.
