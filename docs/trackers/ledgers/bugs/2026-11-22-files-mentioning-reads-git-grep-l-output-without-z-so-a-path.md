---
kind: entry
status: open
title: files_mentioning reads git grep -l output without -z, so a path with a non-ASCII byte comes back quoted and is reported as a name that is no file
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
severity: low
status_since: 2026-11-22
---

## Summary
`files_mentioning` (`src/librarian/tools/mv.rs`) lists the files that cite a stem with `git grep --untracked -l -F -e` and reads the output line by line. Git quotes a path that holds a non-ASCII byte unless the call passes `-z`, so the quoted text, with its quotation marks and octal escapes, is taken for the path. The caller of `doc(move)` then sees a name that is no file in `inbound_path_citations`, `inbound_path_citation_count` and `inbound_citations_cleared`.

## Symptom (Effect)
After `doc(move)`, a citing file under a directory such as `docs/notes-é/` is listed as `"docs/notes-\303\251/bar.md"` (with the quotation marks). A caller who follows the list finds no such file, or never looks for the real one. The count is right and the name is wrong.

## Reproduction
Not run by me. The Opus review of `dac695397` ran `git grep -l` in a scratch repository and read `"docs/notes-\303\251/bar.md"` back, quotation marks included. To repeat: make `docs/notes-é/bar.md` that mentions a stem, `git add` it, and run `git grep --untracked -l -F -e <stem>` with and without `-z`. Then run `doc(move)` for an artifact of that stem and read `inbound_path_citations`.

## Environment
`experiments` at `d2e586523`.

## Root cause
`files_mentioning` builds `git grep --untracked -l -F -e <stem>` and parses the output with `.lines()`. Git's `core.quotepath` quotes non-ASCII bytes in that form, and `-z` is the switch that turns the quoting off. The sibling listing `list_checkout_paths` (`src/librarian/lifecycle/scan.rs`) already reads NUL-separated paths, which is the model.

## Evidence
The review's run, quoted above. Not re-measured in this session. The new key-citation scan does not use `files_mentioning`, and its test `a_markdown_file_under_a_non_ascii_directory_is_rewritten` passes, so the defect is limited to the path-citation fields.

## Fix
Not started. Add `-z` to the call and split on NUL, as `list_checkout_paths` does. Check the exclusion `l != exclude`, which compares a trimmed line, and the three tests that run `files_mentioning` in a child (`files_mentioning_ignores_exported`).

## Tests added
None.

## Resume
Open. Not started. A test with a non-ASCII directory in the fixture, failing first, then the `-z` change.
