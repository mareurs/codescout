---
id: e9a20e79fd93390d
kind: bug
status: open
title: 'BUG: the write path''s is_reserved_name omits the table columns key, class, archived and fields, so those names still get the declare-it-under-fields advice'
tags:
- cluster/hint-composed-without-the-request
opened: 2026-11-19
---

# BUG: the write path's is_reserved_name omits the table columns key, class, archived and fields, so those names still get the declare-it-under-fields advice

## Summary
`write::is_reserved_name` tests `frontmatter::RESERVED_KEYS` and `entry::RESERVED`. `schema::is_reserved_field_name` also reserves the table columns `key`, `class`, `archived` and `fields` (`TABLE_COLUMNS`), and `parse_schema` refuses to declare such a field with `FieldNameReserved`. So for those four names the write path (`apply_fields`, `render_entry`) still returns `WriteProblem::FieldUndeclared`, whose remedy says to declare the name under `fields` in the collection readme. That remedy cannot work. This is the same defect as bug 0c3f2e6c9392410e, for four more names.

## Class fit
A hint composed from the shape of the refusal without the request that caused it: one variant and one remedy serve two causes.

## Symptom (Effect)
`doc(update, id=<entry>, patch={"extra": {"archived": "x"}})` is refused with "is not a writable field of this collection ... declare it under fields in the collection readme"; following that advice makes the readme fail to parse.

## Reproduction
Not run. Read at the code during the review of the fix for 0c3f2e6c9392410e (2026-11-19): `apply_fields` reaches `FieldUndeclared` for these names because `is_reserved_name` is false for them.

## Environment
`experiments` at `2be6c8e30`.

## Root cause
Two predicates for one notion of "reserved": `write::is_reserved_name` (entry names plus frontmatter keys) and `schema::is_reserved_field_name` (also the table columns). Not run; read at `src/librarian/lifecycle/write.rs` and `src/librarian/lifecycle/schema.rs`.

## Evidence
The Opus review of commits `95990cf61`..`2be6c8e30` (session 4bbde027, 2026-11-19), ruling A. It also found that widening `is_reserved_name` to the schema predicate is NOT a safe drop-in:
- A hand-edited stray `archived:` key lands in `meta.fields`, and `validate_entry` flags it as `EntryProblem::FieldUndeclared`. Today the only tool route to repair it is a delete in `apply_fields`, which counts a carried undeclared key as known. With a global widening that delete would be refused as reserved and the repair route would be gone. `a_stray_undeclared_key_can_be_deleted` uses `"colour"`, so it would not catch this.
- `tools/event_create.rs:269` also uses `is_reserved_name`. A `field_patch` on a lifecycle entry for those four names is written today as a stray invalid key; a widening would refuse it with a remedy that does not fit.

## Hypotheses tried
N/A.

## Fix
Not started. Direction from the review: choose `WriteProblem::FieldReserved` only when a table-column name is being SET (the `!known` set branch and `render_entry`), and keep deleting a carried stray key allowed. Add `TABLE_COLUMNS` to the text's list, which needs `is_reserved_field_name` or `TABLE_COLUMNS` reachable at `pub(crate)`. Do not widen `is_reserved_name` globally.

## Tests added
N/A. Not fixed yet.

## Workarounds
Do not set these four names through `doc(update)`; they are written by the write path.

## Resume
Start from the `## Fix` direction. Read `apply_fields` and `render_entry` in `src/librarian/lifecycle/write.rs` and the `FieldReserved` text built by `field_reserved_text`.

## References
Bug 0c3f2e6c9392410e (the fix for the other reserved names, `488573762`, `927396faa`).
