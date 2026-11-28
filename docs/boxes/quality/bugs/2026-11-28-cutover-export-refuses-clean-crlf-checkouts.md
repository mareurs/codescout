---
kind: entry
status: open
title: Cutover export refuses clean CRLF checkouts
anchors:
- src/librarian/cutover/apply.rs sha256:fb9a6c07cb7c3fed561c43f7686c9f32a746d4fcc0312cdbe6914c6106084cb6
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
severity: medium
status_since: 2026-11-28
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
