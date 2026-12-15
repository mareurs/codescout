---
kind: entry
status: open
title: Box new reports an invalid template header one problem per call
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:anonymous'
severity: low
status_since: 2026-12-15
anchors:
- src/cli/boxes/templates.rs#parse sha256:00befb5aa3b63845035669c66794e42ce7e48f93006bf933a5042d4b5a18ba87
---

## Summary

A template folder with an overlong `summary`, `version: 0`, and a stream missing `exit_when` required three refused `box new` calls to discover those problems. The temporary-repository CLI control fixed one field between calls and received exit 2 each time.

## Reproduction and cause

On `87040ffe2`, `a_template_reports_metadata_and_collection_errors_together` failed with only the `summary` diagnostic. Template-specific checks returned at the first error, ahead of the collection validator that already collects its errors.

## Fix and verification

The template parser collects independent metadata and collection schema errors in the same refusal. It removes template-only fields before validating the collection and emits one `lifetime` diagnostic for a missing or invalid value. Both new regressions passed in the targeted run of 127 tests covering template parsing and box creation. Integration verification is pending.

Source friction: `quality/frictions/2026-12-14-box-new-with-a-template-folder-refuses-one-check-per-call`.
