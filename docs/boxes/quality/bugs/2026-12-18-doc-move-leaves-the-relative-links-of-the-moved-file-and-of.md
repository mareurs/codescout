---
kind: entry
status: open
title: doc move leaves the relative links of the moved file and of citing files broken
anchors:
- src/librarian/tools/mv.rs sha256:cf939325820f46069fa1fed669ebd13158af924e6e5d372d946400ac7710959a
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> open codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
severity: med
status_since: 2026-12-19
unverified: not reproduced on HEAD at filing; taken from the friction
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
In src/librarian/tools/mv.rs: `the_relative_links_of_the_moved_file_are_pointed_at_their_targets_again` (bytes of the moved file: inline links, a reference definition and a #fragment re-pointed; URL, anchor, absolute path and `[[key]]` left; frontmatter kept) and `a_move_within_one_folder_leaves_the_relative_links_alone`.

## Resume
Half fixed in 9249eebc3: the OUTBOUND links of the moved file are re-pointed after the rename (the repair `box mv`, promote and repoint make; `outbound_links_rewritten` and `outbound_links_failed` in the answer). Gate green; with the repair switched off the first test fails. Not run: a real `doc(move)` with the installed binary on a checkout (the tests call the tool's `call` on a fixture checkout).
Still open: the INBOUND half, the relative links and path citations of OTHER files to the moved file, which `inbound_path_citations` only lists. Do not edit them before the inbound list has a class (bug 2026-12-18-the-inbound-citation-list-of-a-move-has-no-class-so-an): an immutable document (audit log, archived issue, preregistration) would be repointed. Then the same relayout repair applies to each citing file with the pair (old path, new path). The pre-commit hook 'warn when a moved path is still cited' did not see the 11 broken links of the report: its blind spot (relative links) is also open.
