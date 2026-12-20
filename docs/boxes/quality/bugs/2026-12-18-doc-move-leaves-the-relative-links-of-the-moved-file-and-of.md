---
kind: entry
status: fixed
title: doc move leaves the relative links of the moved file and of citing files broken
anchors:
- src/librarian/tools/mv.rs sha256:cf939325820f46069fa1fed669ebd13158af924e6e5d372d946400ac7710959a
claimed_by: codescout:53442150-b8fe-42da-8e11-5db8672645c2
closed: 2026-12-20
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> open codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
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
Half fixed in 9249eebc3: the OUTBOUND links of the moved file are re-pointed after the rename (the repair `box mv`, promote and repoint make; `outbound_links_rewritten` and `outbound_links_failed` in the answer). Gate green; with the repair switched off the first test fails. 
Inbound half, once the inbound list had a class (c59bbcbd6): `doc(move)` points the path citations and relative links of the live markdown files at the new path (`relayout::rewrite_moved_path`; answer fields `path_citations_rewritten` and `path_citations_failed`; `stage_also` names the files). It skips records (`classify::is_record`), files outside the key space, local entry files and non-markdown files, and never edits a frontmatter: a frontmatter line that names the old path is in `path_citations_failed`. Test: `the_live_files_that_cite_the_old_path_are_pointed_at_the_new_one` (exact bytes of four files and the failed list; with the write loop disabled it fails). Gate green, released. Not shown: a real doc(move) with the installed binary on this repository; source files (.rs, .py) that cite the old path stay listed for hand edit; the hook blind spot is closed below.
Hook, merged on experiments without the gate (the disk of the restored machine was too small for it; no Rust changed): `scripts/pre-commit-moved-links.py` warns (never refuses) when a staged rename moves a .md file to another folder and a relative link of that file resolved at HEAD but does not resolve against the index. The old hook 'warn when a moved path is still cited' (`pre-commit-orphaned-citations.sh`) reads the citers of the moved file, so it caught inbound relative citations; the blind spot was the moved file's OWN outbound links. Tests: `tests/hooks-discrimination.sh` section 12b, 15 checks (482 passed; the 1 failure, `a live owner gets an address`, also fails on experiments before the change). Not shown: the hook on a real commit; the full gate.

## Closed

Fixed by 9249eebc3 (fix_outbound_links, src/librarian/tools/mv.rs) and c59bbcbd6 (fix_inbound_paths, mv.rs:182, rewrite_moved_path relayout.rs:794). Tests the_relative_links_of_the_moved_file_are_pointed_at_their_targets_again (mv.rs:1692), a_move_within_one_folder_leaves_the_relative_links_alone (:1730), the_live_files_that_cite_the_old_path_are_pointed_at_the_new_one (:1608). Residual: source files (.rs, .py) are listed for a hand edit; a frontmatter naming the old path is reported in path_citations_failed; no real doc(move) with the installed binary was run.
