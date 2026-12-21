---
kind: entry
status: fixed
title: box repoint rewrites a history sentence and a pointer to a split ledger as if the whole file moved
anchors:
- docs/boxes/scripts/repoint.py sha256:d183f228b8e567ab2bd536ffdb537e15d71ec19c508a49c4607f10a616ee8cb8
closed: 2026-12-21
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-20 open -> landed codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-21 edited:unverified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: med
status_since: 2026-12-21
unverified: 'CLEARED: verified via test_repoint.py (28/28), test_repoint_files.py (15/15), and live codescout py repoint.py dry-run on a scratch repo (archive skipped, directory skip segment-boundary matched, split-ledger WIN-38 previewed, WIN-99 flagged unmapped).'
---

**From friction:** 2026-12-17-box-repoint-rewrites-a-history-sentence-and-a-pointer-to-a

## Summary
`box repoint` rewrites every citation of a moved path blindly. When a ledger splits in two (entries to a box, prose to a notes file) there is no single new path, so some rewrites are false. Also `skip` matches a path suffix, so a directory cannot be skipped, and the dry run lists archived documents although the help says they are not read.

## Symptom
Moving a tracker to a research file and its 37 issues to a box: the apply turned `**Tracker:** WIN-38 in <old tracker>` into `WIN-38 in <new notes file>` (WIN-38 is a box entry), and a history sentence about the old file's table into the same sentence about the notes file, which never had that table. The dry run listed about 35 documents with 60 citations, 25 of them under `docs/issues/archive/`.

## Reproduction
Move a tracker whose entries go to a box and whose prose goes to a notes file; run `box repoint` dry run, then apply on live documents. Not reproduced on HEAD at filing.

## Root cause
Not analysed. A citation is rewritten without reading its sentence; the skip option is a suffix match; the archive exclusion in the help is not honoured by the dry run.

## Evidence
Reporter reverted five documents with `git checkout --` and edited two pointers by hand.

## Fix
Fixed in `848df773a` on `experiments`: `docs/boxes/scripts/repoint.py` now skips archived rows/folders/frontmatter (matching `doctor.rs::row_is_archived`, excluding `docs/boxes/`), matches `skip` entries on directory segment boundaries, prints touched line previews in dry-run mode while keeping `apply` output compact, and accepts split-ledger `moves` objects (`{"file": "...", "entries": {"WIN-38": "..."}}`) rewriting mapped entry citations and flagging unmapped ones instead of pointing them at `file`. `build()` and `patterns()` remain backwards-compatible for `scripts/repoint_files.py`.

## Tests added
Added 5 tests in `docs/boxes/scripts/tests/test_repoint.py` (archived skipping + `docs/boxes/archive` exemption, directory `skip` segment boundaries, dry-run line previews vs compact apply, split-ledger mapped/unmapped entries, backwards-compatibility for `repoint_files.py`). Verified: 55/55 passed (`test_repoint.py`, `test_repoint_files.py`, `test_box_verbs_have_tests.py`, `test_box_verbs_write_only_through_the_door.py`).

## Resume
Merged to `experiments` (`848df773a`); awaiting live verification.

## Fix provenance

- **SHA:** `848df773aa7f1c4dc64fded6dd666bfa258bc00c` (`feat/triage-2-cleanup`)
- **patch-id:** `4154602dd3f9cf859c01c99ae1dcd4e89207ff1c`

## Closed

Verified fix 848df773a: docs/boxes/scripts/tests/test_repoint.py (28/28 passed), tests/test_repoint_files.py (15/15 passed), and live dry-run via codescout py docs/boxes/scripts/repoint.py on a scratch repo (archive/old.md skipped, skip: ["docs/trackers"] respected, split-ledger WIN-38 previewed on L1, WIN-99 flagged unmapped).
