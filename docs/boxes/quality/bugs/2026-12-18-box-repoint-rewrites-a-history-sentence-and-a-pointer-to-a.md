---
kind: entry
status: open
title: box repoint rewrites a history sentence and a pointer to a split ledger as if the whole file moved
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: med
status_since: 2026-12-18
unverified: not reproduced on HEAD at filing; taken from the friction
anchors:
- docs/boxes/scripts/repoint.py sha256:d183f228b8e567ab2bd536ffdb537e15d71ec19c508a49c4607f10a616ee8cb8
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
Let a mapping carry separate targets per citation kind (entry key vs file); honour the archive exclusion; allow a directory in `skip`; print the sentence each rewrite touches.

## Tests added
None.

## Resume
Reproduce on a split-ledger fixture; decide the multi-target mapping.
