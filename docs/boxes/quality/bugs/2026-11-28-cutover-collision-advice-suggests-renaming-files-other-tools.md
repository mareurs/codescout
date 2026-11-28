---
kind: entry
status: open
title: Cutover collision advice suggests renaming files other tools read by name
anchors:
- src/librarian/cutover/rename.rs sha256:81b4fe7a95592f99de37f06fb2b9a6775dc850ea56f51351d75bd1064cfdfa56
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
severity: low
status_since: 2026-11-28
---

## Summary
A duplicate document key can lead cutover to propose renaming a protected file and omit a usable alternative for its peer.

## Symptom
`key collision`, with a proposed rename under `.codescout/`.

## Reproduction
At `75669938e`, plan a checkout containing `.codescout/render.md`, `docs/render.md` and `docs/docs-render.md`.

## Root cause
The duplicate-key branch calls `suggestion_for` without consulting `CodeRefs`; it also stops when the folder-prefixed candidate is taken.

## Evidence
Windows report `5eee095db`, section 5.

## Fix
Suppress suggestions for protected paths and search for an available suffix for other candidates.

## Tests added
`collision_suggests_renaming_the_file_other_tools_do_not_read` failed before the fix and passed afterwards. `a_taken_suggestion_gets_an_available_suffix` covers root-level paths and an occupied candidate.

## Resume
Confirm with the original checkout when available.
