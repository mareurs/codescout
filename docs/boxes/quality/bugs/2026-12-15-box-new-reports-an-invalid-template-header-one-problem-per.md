---
kind: entry
status: fixed
title: Box new reports an invalid template header one problem per call
anchors:
- src/cli/boxes/templates.rs#parse sha256:00befb5aa3b63845035669c66794e42ce7e48f93006bf933a5042d4b5a18ba87
closed: 2026-12-17
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:anonymous'
- '2026-12-15 open -> landed codescout:anonymous'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary

A template folder with an overlong `summary`, `version: 0`, and a stream missing `exit_when` required three refused `box new` calls to discover those problems. The temporary-repository CLI control fixed one field between calls and received exit 2 each time.

## Reproduction and cause

On `87040ffe2`, `a_template_reports_metadata_and_collection_errors_together` failed with only the `summary` diagnostic. Template-specific checks returned at the first error, ahead of the collection validator that already collects its errors.

## Fix and verification

The template parser collects independent metadata and collection schema errors in the same refusal. It removes template-only fields before validating the collection and emits one `lifetime` diagnostic for a missing or invalid value. Both new regressions passed in the targeted run of 127 tests covering template parsing and box creation. Integration verification is pending.

Source friction: `quality/frictions/2026-12-14-box-new-with-a-template-folder-refuses-one-check-per-call`.

## Fix provenance

- **SHA:** `ab7633ad4037d4faf6b29e5b71cbab8651061510` (`fix/box-template-validation`)
- **patch-id:** `04be73d98ee32cb1ee88f50e982e204ac2c0d722`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: patch of ab7633ad4 is in HEAD; cli::boxes::templates::tests::a_template_reports_metadata_and_collection_errors_together and template_field_errors_are_reported_without_reclassifying_them pass in a full nextest --lib run (13210 passed).
