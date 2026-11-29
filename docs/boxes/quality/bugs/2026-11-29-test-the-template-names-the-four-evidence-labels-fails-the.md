---
kind: entry
status: fixed
title: 'test_the_template_names_the_four_evidence_labels fails: the frictions readme cites its template as a wikilink, the test wants entry-template.md'
anchors:
- docs/boxes/quality/frictions/readme.md sha256:e67cd9ae83681392e0204927ee71f086f3904e4eaaa04f50cf7b6afb35b7149d
closed: 2026-11-29
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-29 open -> fixed codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-29
---

**Summary:** `tests/test_box_frictions_schema.py::test_the_template_names_the_four_evidence_labels` fails in the gate's Python lane on `experiments`. Not caused by the file-contract branch (it does not touch that readme or test).

**Symptom:** `assert 'entry-template.md' in README.read_text()` fails. The readme (line 71) holds `anchored in [[entry-template|the template]]`, the wikilink citation form of the identity cutover, and no literal `entry-template.md`.

**Reproduction:** the Python lane of `./scripts/gate.sh`, or `python3 -I -m pytest tests/test_box_frictions_schema.py -k four_evidence_labels` (needs pytest). `git rev-parse HEAD` 3eb70ed6c and later.

**Root cause:** the readme now cites its template as `[[entry-template|the template]]`; the test still looks for the literal text `entry-template.md`. Which commit rewrote the citation is not investigated.

**Fix:** make the test accept the wikilink form (assert `[[entry-template` or resolve the citation), as the cutover work does for other docs.

**Resume:** run the Python lane after the change.

## Closed

No longer reproduces. Verified 2026-11-29 on committed code at 1b1d8ef41 in a clean detached worktree of experiments: pytest tests/test_box_frictions_schema.py, 3 passed. Probably fixed by 317195ef2 (patch-id 6a9777e9ba1e); I did not bisect, so the cause is not confirmed.
