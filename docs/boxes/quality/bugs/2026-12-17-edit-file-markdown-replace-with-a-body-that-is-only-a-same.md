---
kind: entry
status: fixed
title: edit_file markdown replace with a body that is only a same-level heading silently deletes the section body
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 open -> fixed codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: med
status_since: 2026-12-17
---

## Observed

`edit_file(heading="## Old", action="replace", body="## New")` on a file with three body lines under `## Old` leaves `## New` with no body. The answer is `status: ok`, `lines: ["3-3"]`, with no warning and no `replaced_subsections` notice. Reproduced 2026-12-17 on a scratch file: three body lines gone, `## Next` untouched.

## Cause

`src/markdown/section_edit.rs` (the `replace_heading` binding, near line 170) treats a first line that is a heading of the same level as the replacement for the target heading. When the body is only that line, the replacement is only a heading. The shrink guard compares whole-file totals, so a 34-line wipe in a 442-line file (7.7%) stays far below its 50% threshold. `doc update` shares `plan_section_edit` (`src/librarian/tools/update.rs`).

## Fix direction

When the replacement holds a heading and no body, and the old section had a body, refuse and say how to rename a heading: send the new heading line followed by the full body. Or answer with the count of body lines dropped. Applies CLAUDE.md "Parsers Over a Namespace": the parser owes an escape and a disambiguator.

## Progress, 2026-12-17

Fixed on branch `fix/replace-heading-only` (worktree `.worktrees/fix-replace-heading-only`), commit `47aa227821505586891c5d46c926dd4a7bbd332e`, patch-id `9d4e54598c8ffe8456ef3a6597f09f66e12ecf56`. `plan_section_edit` now refuses a same-level heading-only body over a non-empty section, names the line count, gives the rename call and accepts `force=true` for a deliberate wipe. Four tests in `src/tools/markdown/tests.rs` (the refusal failed before the guard, the other three pin what stays allowed). 307 tests of `tools::markdown`, `markdown::section_edit` and `librarian::tools::update` pass. Not merged: the full gate runs once at integration, and merging into `experiments` needs the operator's word.

## Source

Friction F-10 of knowledge-log/embedder-stack-ops-session-log (2026-09-17, a 34-line plan section lost, recovered only from git). Verified still live by the D16 sweep of 2026-12-17.

## Closed

Fixed by 2c72c6df0 on experiments. plan_section_edit refuses a same-level heading-only body over a non-empty section, names the line count, gives the rename call and accepts force=true. Gate green on the rebased tip (14518 Rust tests, 3465 Python).

## Fix provenance

- **SHA:** `2c72c6df035724500f75b26b81b968ea7e90831a` (`experiments`)
- **patch-id:** `9d4e54598c8ffe8456ef3a6597f09f66e12ecf56`
