---
kind: entry
status: fixed
title: edit_code replace turns every CRLF line ending of the file into LF
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: edit_code action replace
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-009, reported 2026-11-17.

**Did:** Created a 10-line CRLF Python file in the Python fixture with three functions (`one`, `two`, `three`), counted bytes, replaced only the middle function, counted again, deleted the file: `edit_code(action="replace", symbol="two", path="library/crlf_probe.py", body="def two():\n    return 22", workspace=<fixture root>)`. Counts via `python3 -c "d=open(p,'rb').read(); print(d.count(b'\r\n'), d.count(b'\n'))"`.

**Expected:** Only the replaced lines change. Untouched lines keep CRLF, and the new lines use the file's dominant ending.

**Got:**

```
before:  crlf= 10  lf= 10
reply:   {"status":"ok","replaced_lines":"5-6","rel_path":"library/crlf_probe.py"}
after:   crlf= 0   lf= 10
```

All ten line endings are LF, including the lines of `one` and `three` that were not edited.

**Repro:** 1/1 (a subagent saw the same on a separate file).

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces. CRLF count went from 10 to 0 after replacing one function. Filed as `docs/issues/archive/2026-11-17-edit-code-replace-turns-every-crlf-line-ending-of-the-file-into-lf.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`). `write_lines` keeps the dominant line ending of the file on disk, so `replace` and `remove` keep CRLF; `insert` converts its final text when the original was CRLF. Issue: `docs/issues/archive/2026-11-17-edit-code-replace-turns-every-crlf-line-ending-of-the-file-into-lf.md`. `write_lines` is unit-tested; the `insert` conversion is not covered by a test.

**Verified live:** 2026-11-17 on server build `60382d8d6`, CRLF probe file: `replace` kept 10 CRLF of 10 lines (it was 0 before the fix) and `insert` gave 12 CRLF of 12 lines. `remove` was not run.

**Cost:** A one-function edit becomes a whole-file diff. That is noisy in review and harmful on repositories that enforce CRLF; a formatter or a Windows checkout then flips it back.

**Known?** No. Only the markdown path has a CRLF issue: `docs/issues/archive/2026-07-17-edit-markdown-scoped-edit-no-crlf-tolerance.md`.

**Idea:** Detect the dominant line ending of the file and apply it to the spliced body. Leave the rest of the bytes untouched.
