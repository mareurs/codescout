---
kind: entry
status: fixed-verified
title: 'box now: a lone ''-'' as text replaces the section with a literal ''-'' and flush commits the loss'
closed: 2026-12-15
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: 7b72cbf1-39c2-4d0c-844c-d4d81f0705a3
severity: low
status_since: 2026-12-15
tool: codescout box now
---

## Evidence (auto)

- row 577637 · call:box runtime/residuals/now · - · 2026-12-13 09:27:42.500 · exit code 2: `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)

## Closed

Fixed on experiments (merge 1c8e0e506): now reads a lone - and --text - as the text on stdin; the lone - no longer lands as a literal.
