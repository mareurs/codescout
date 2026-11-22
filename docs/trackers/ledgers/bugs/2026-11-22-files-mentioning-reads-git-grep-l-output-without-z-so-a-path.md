---
kind: entry
status: fixed
title: files_mentioning reads git grep -l output without -z, so a path with a non-ASCII byte comes back quoted and is reported as a name that is no file
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
---

## Summary
`files_mentioning` (`src/librarian/tools/mv.rs`) lists the files that cite a stem with `git grep --untracked -l -F -e` and reads the output line by line. Git quotes a path that holds a non-ASCII byte unless the call passes `-z`, so the quoted text, with its quotation marks and octal escapes, is taken for the path. The caller of `doc(move)` then sees a name that is no file in `inbound_path_citations`, `inbound_path_citation_count` and `inbound_citations_cleared`.

## Symptom (Effect)
After `doc(move)`, a citing file under a directory such as `docs/notes-é/` is listed as `"docs/notes-\303\251/bar.md"` (with the quotation marks). A caller who follows the list finds no such file, or never looks for the real one. The count is right and the name is wrong.

## Reproduction

Run as a test in a child with git config ignored (`GIT_CONFIG_GLOBAL=/dev/null`): `files_mentioning` returned `"docs/\\303\\251-untracked.md"` and `"docs/notes-\\303\\251/bar.md"`, quotation marks and octal escapes included.

## Environment
`experiments` at `d2e586523`.

## Root cause

`files_mentioning` (`src/librarian/tools/mv.rs`) ran `git grep --untracked -l -F -e <stem>` and parsed the output with `.lines()` and a trim. Git quotes a path with a non-ASCII byte unless `-z` is passed. Measured by the failing test above.

## Evidence
The review's run, quoted above. Not re-measured in this session. The new key-citation scan does not use `files_mentioning`, and its test `a_markdown_file_under_a_non_ascii_directory_is_rewritten` passes, so the defect is limited to the path-citation fields.

## Fix

The call has `-z` and the output is split on NUL, as the sibling `list_checkout_paths` reads paths. A name is no longer trimmed: it is the bytes git wrote. The `exclude` comparison therefore uses the real name.

## Tests added

`files_mentioning_names_a_file_under_a_non_ascii_directory_by_its_real_path` in `src/librarian/tools/mv.rs`: a tracked and an untracked file under non-ASCII names, and the exclusion of one by its real name. A mutation that drops `-z` and splits on newlines fails it. The three `files_mentioning_ignores_exported` tests still pass; the module has 59 green tests.

## Resume

none.

## Fix provenance

- **SHA:** `e45248910` (`experiments`)
- **patch-id:** `4b46bd9e8159b3bb4cbf28c617a60e0380654e77`
