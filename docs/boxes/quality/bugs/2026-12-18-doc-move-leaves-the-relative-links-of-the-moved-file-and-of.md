---
kind: entry
status: open
title: doc move leaves the relative links of the moved file and of citing files broken
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: med
status_since: 2026-12-18
unverified: not reproduced on HEAD at filing; taken from the friction
anchors:
- src/librarian/tools/mv.rs sha256:cf939325820f46069fa1fed669ebd13158af924e6e5d372d946400ac7710959a
---

**From friction:** 2026-12-17-doc-move-leaves-the-relative-links-of-the-moved-file-broken

## Summary
`doc(move)` of a flat tracker mints a new id and rewrites key citations only. It rewrites neither the relative markdown links inside the moved file nor relative or path citations in other files; it only lists them in `inbound_path_citations`.

## Symptom
Moving a file from `docs/trackers/` to `docs/research/`: `key_citations_rewritten: []` every time, and 11 links of the moved file no longer resolved (for example `(local-semantic-evaluator-design.md)`, `(archive/retrieval-benchmark.md)`). They were found only after the commit; the pre-commit hook "warn when a moved path is still cited" passed without seeing them.

## Reproduction
Move a document with relative links to a sibling directory with `doc(move)`; check its links. Not reproduced on HEAD at filing.

## Root cause
Not analysed; the move code is in src/librarian/tools/mv.rs and src/librarian/tracker_migration/inventory.rs lists the inbound hits.

## Evidence
Reporter wrote a helper script to rewrite inbound citations in three spellings (full path, relative path, id) and the outbound links, and repaired the links in a follow-up commit.

## Fix
One move verb that does the whole job and checks that every relative link of the moved file and of each citing file still resolves.

## Tests added
None.

## Resume
Reproduce, then rewrite outbound relative links and check resolution after the move.
