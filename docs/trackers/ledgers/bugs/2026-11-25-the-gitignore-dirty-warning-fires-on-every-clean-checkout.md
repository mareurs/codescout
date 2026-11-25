---
kind: entry
status: open
title: The .gitignore dirty warning fires on every clean checkout under core.autocrlf or an eol filter
anchors:
- src/cli/boxes/files.rs sha256:e3d592a4ce5879f8996ec6d8e0b6d2c5592854320777bdbb5d5ff78fbb5e26c2
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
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
