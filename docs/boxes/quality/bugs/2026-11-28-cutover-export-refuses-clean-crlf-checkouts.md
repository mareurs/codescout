---
kind: entry
status: wontfix
title: Cutover export refuses clean CRLF checkouts
anchors:
- src/librarian/cutover/apply.rs sha256:fb9a6c07cb7c3fed561c43f7686c9f32a746d4fcc0312cdbe6914c6106084cb6
closed: 2026-12-06
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:anonymous'
- '2026-12-06 landed -> wontfix codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: medium
status_since: 2026-12-06
---

## Summary
`cutover export` refuses changes and renames for CRLF checkouts of LF blobs.

## Symptom
`changed since HEAD: commit or revert it, then run again`.

## Reproduction
At `75669938e`, export a planned edit and rename with `core.autocrlf=true` and CRLF working copies of LF blobs.

## Root cause
`rename_step` and `text_step` compare working-copy text with committed text byte for byte.

## Evidence
Windows report `5eee095db`, section 1. The first export refused 132 paths with `i/lf w/crlf`.

## Fix
Compare EOL-only differences with Git's clean conversion before accepting a write or rename.

## Tests added
`export_accepts_a_clean_crlf_checkout_for_writes_and_renames` failed before the fix and passed afterwards. It also checks that a real edit and a `-text` path are refused.

## Resume
Confirm with the original checkout when available.

## Fix provenance

- **SHA:** `1668e3b278cd17ef3191b0e676c012a2b5b305cb` (`bug/copilot-cli-handshake-and-migration-frictions`)
- **patch-id:** `6bbc666500f316d98ecb86aa482bb9df30d65434`

## Closed

The fix landed in `1668e3b27` but was never confirmed on the original checkout; `cutover export` is deleted on branch e8-6 (`d61a68179`), so there is nothing left to confirm.
