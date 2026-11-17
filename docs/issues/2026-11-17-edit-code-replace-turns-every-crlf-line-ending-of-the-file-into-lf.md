---
id: '5188180e526ae269'
kind: bug
status: open
title: 'BUG: edit_code replace turns every CRLF line ending of the file into LF'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- edit_code
opened: 2026-11-17
severity: medium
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

Detect the dominant line ending of the file and apply it to the spliced body. Leave the rest of the bytes untouched. Add a test with a CRLF file.

## References

- Ledger entry `2026-11-17-edit-code-replace-turns-every-crlf-line-ending-of-the-file` in `docs/trackers/ledgers/albert-feedback/`.
