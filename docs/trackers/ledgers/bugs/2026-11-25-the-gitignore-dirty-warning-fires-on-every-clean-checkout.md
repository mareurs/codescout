---
kind: entry
status: fixed
title: The .gitignore dirty warning fires on every clean checkout under core.autocrlf or an eol filter
anchors:
- src/cli/boxes/files.rs sha256:e3d592a4ce5879f8996ec6d8e0b6d2c5592854320777bdbb5d5ff78fbb5e26c2
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
The warning added for the dirty root `.gitignore` (files.rs:103-117) compares `git show HEAD:./.gitignore` plus the appended line with the working tree. Under `core.autocrlf=true` or a `.gitattributes` eol filter the blob has LF and the working tree has CRLF, so the warning fires on a clean checkout. It is noise, and it matters for the Windows/Wine lane. Found by the review of the fix for the dirty-gitignore bug.

## Reproduction
Scratch repo: working tree `target/\r\n`, HEAD `target/\n`; `git diff HEAD` shows only the `.hidden/` line.

## Fix
Compare in git's normalization, for example `git diff HEAD --numstat -- .gitignore` equal to `1\t0`, or `git hash-object --path`.

## Also
The warning is missing on two more paths that print `.gitignore`: `with_gitignore_note` (the add/edit `--hidden` refusal hint) and the branch "added the line but git still does not ignore" that sends `.gitignore` into box new's `also_commit` (new.rs:889). `close_failed` in promote.rs names no index entry or children for a split promote whose close fails.

## Resume
Fix the comparison first, then add the warning to the two paths.

## Fix provenance

- **SHA:** `e032f9229904d552c62645a8ce415d5caf8edca0` (`experiments`)
- **patch-id:** `b9b96430e906e99bd80810aec4c66b7e14b2e0ff`

## Closed

Fixed by e032f9229 (patch-id b9b96430e906e99bd80810aec4c66b7e14b2e0ff): gitignore_has_other_changes now hashes the working .gitignore and HEAD's blob plus the appended line with `git hash-object --path=.gitignore` and compares the ids, so the CRLF of a checkout under core.autocrlf or an eol attribute is no change. Tests: the_note_of_the_append_compares_in_gits_eol_normalization (failed on the old code), the_note_of_the_append_judges_an_untracked_or_deleted_gitignore_against_head. The follow-ups of ## Also (the warning on with_gitignore_note and on the also_commit branch of new.rs, and close_failed in promote.rs) are not fixed by this commit and stay open.
