---
kind: entry
status: open
title: 'Minors of the fix7 batch: show --json --section, weak tests, box new warning order, move error paths'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-11-25
---

## Summary
Minors found by the review of the six fix7 commits (6970b3d92, 3d73d214f, b352a844a, 39261602e, 5b3b34138, 8bcd30b29).
- M1 `read.rs:657` `!opts.full` is always true with `--section`; `--json --section` still returns the whole `files` array.
- M2 test `show_of_an_archived_stream_entry_lists_its_files_by_repository_path` (read.rs:2481) passes with or without the removed `/archive` strip.
- M5 `box new` still prints the dirty-.gitignore warning after the commit line (`render_made` new.rs:1189 via `with_notes` read.rs:63-83); attach, promote and the skeleton print it before.
- M6 test `a_crlf_gitignore_that_cannot_be_read_counts_as_other_changes` (files.rs:1649) does not assert that the committed blob holds `\r`; a global text=auto attributes file could send it through the wrong branch.
- M7 `move_entry_files` files.rs:946 `Err(e) => return Err(e)` drops the collected conflicts and names no path; the missing-parent hint test asserts the OS message text (promote.rs:2204).
- M8 the cause assertion in the promote hint test (promote.rs ~2139-2150) passes with the fix reverted (one conflicting file only).
- M9 the entry `box-new-override` was closed fixed, but the symlinked-.gitignore note was not done and its new test pins existing behaviour.

## Fix
One small change each; M1 and M5 change an answer, the rest are tests or an error path.

## Resume
Start with M1 (`--json --section`) and M5 (warning order of `box new`).
