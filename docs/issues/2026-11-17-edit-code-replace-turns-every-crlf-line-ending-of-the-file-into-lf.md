---
id: '5188180e526ae269'
kind: bug
status: fixed
title: 'BUG: edit_code replace turns every CRLF line ending of the file into LF'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- edit_code
closed: 2026-11-17
opened: 2026-11-17
severity: medium
unverified: remove on a CRLF file was not run live (it shares write_lines with replace). A file with mixed endings takes the dominant one, so its minority endings change.
---

# BUG: edit_code replace turns every CRLF line ending of the file into LF

## Summary

Replacing one function with `edit_code(action="replace")` in a CRLF file rewrites every line ending of the file to LF, including the lines that were not edited. A one-function edit becomes a whole-file diff. Reported by Albert (finding A-009, batch `albert-feedback-2026-11-part2`).

## Class fit

No reserved class fits: the write path normalises line endings to LF as a side effect of splicing the new body, and no other record in the roster shares that mechanism. `cluster/unclassified` keeps that uncertainty. Only the markdown path has a CRLF record (`docs/issues/archive/2026-07-17-edit-markdown-scoped-edit-no-crlf-tolerance.md`).

## Symptom (Effect)

A 10-line CRLF Python file with three functions in the Python fixture; replace only `two`:

```
before:  crlf= 10  lf= 10
edit_code(action="replace", symbol="two", path="library/crlf_probe.py", body="def two():\n    return 22", workspace=<fixture root>)
-> {"status":"ok","replaced_lines":"5-6","rel_path":"library/crlf_probe.py"}
after:   crlf= 0   lf= 10
```

## Reproduction

1/1 on build `325a43f86` (2026-11-17), probe file deleted afterwards. Albert: 1/1 on `afac1bb72`; a subagent saw the same on another file.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not investigated.

## Evidence

- Byte counts before and after, from `python3 -c "d=open(p,'rb').read(); print(d.count(b'\r\n'), d.count(b'\n'))"`, 2026-11-17.

## Hypotheses tried

None.

## Workarounds

Convert the file after the edit, or avoid `edit_code replace` on CRLF files.

## Resume

Fixed by `7eab3a15d`. See Fix.

## Fix

The cause: `edit_code` split the file with `str::lines`, which strips `\r\n`, and `write_lines` joined with `\n`. `write_lines` (`src/symbol/edit.rs`) now reads the file as it stands on disk and joins with its dominant ending (`dominant_line_ending`: CRLF when CRLF endings outnumber bare LF endings). That covers `replace` and `remove`, and their rollbacks. `do_insert` writes through `atomic_write`, so it converts its final text to CRLF when the original was CRLF.

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

Three tests in `src/tools/symbol/tests.rs`: `write_lines_keeps_the_crlf_endings_of_a_crlf_file` and `write_lines_keeps_crlf_without_adding_a_trailing_newline` (both failed against the old writer, measured 2026-11-17) and the control `write_lines_keeps_lf_when_lf_dominates_the_file`.

## Verified live

2026-11-17 on server build `60382d8d6`, a 10-line CRLF Python file in the fixture (deleted afterwards): before 10 CRLF and 10 LF; after `edit_code(action="replace", symbol="two")` 10 CRLF and 10 LF (it was 0 and 10 before the fix); after `edit_code(action="insert", position="after", symbol="three")` 12 CRLF and 12 LF. So `replace` and `insert` keep CRLF. `remove` was not run live.

## References

- Ledger entry `2026-11-17-edit-code-replace-turns-every-crlf-line-ending-of-the-file` in `docs/trackers/ledgers/albert-feedback/`.
