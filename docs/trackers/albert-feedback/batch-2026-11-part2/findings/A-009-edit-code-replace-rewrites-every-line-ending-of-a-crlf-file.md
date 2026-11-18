# A-009 — `edit_code(action="replace")` on a CRLF file rewrites every line ending in the file

- **Kind:** bug
- **Severity:** med (whole-file diff for a one-function edit)
- **Surface:** `edit_code` (action `replace`)
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** created a 10-line CRLF Python file in the Python fixture with three functions (`one`, `two`, `three`) using `python3 -c "open(p,'wb').write(b'def one():\r\n    return 1\r\n\r\n\r\ndef two():\r\n    return 2\r\n…')"`, counted bytes, replaced only the middle function, counted again, deleted the file:

`edit_code(action="replace", symbol="two", path="library/crlf_probe.py", body="def two():\n    return 22", workspace=<fixture root>)`

Counts via `python3 -c "d=open(p,'rb').read(); print(d.count(b'\r\n'), d.count(b'\n'))"`.

**Expected:** only the replaced lines change; untouched lines keep CRLF, and the new lines use the file's dominant ending.

**Got:**

```
before:  crlf= 10  lf= 10
reply:   {"status":"ok","replaced_lines":"5-6","rel_path":"library/crlf_probe.py"}
after:   crlf= 0   lf= 10
```

All ten line endings are LF, including the lines of `one` and `three` that were not edited.

**Repro:** 1/1, measured 2026-11-17 (a subagent saw the same on a separate file).

**Measured:** 2026-11-17: byte counts before and after, from the commands above.

**Root cause:** not investigated.

**Evidence:** quoted above.

**Cost:** a one-function edit becomes a whole-file diff, noisy in review and harmful on repositories that enforce CRLF; a formatter or a Windows checkout then flips it back.

**Known?** No. Only the markdown path has a CRLF issue: `docs/issues/archive/2026-07-17-edit-markdown-scoped-edit-no-crlf-tolerance.md`.

**Idea:** detect the dominant line ending of the file and apply it to the spliced body; leave the rest of the bytes untouched.
