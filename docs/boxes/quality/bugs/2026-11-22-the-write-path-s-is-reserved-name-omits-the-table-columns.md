---
kind: entry
status: fixed
title: the write path's is_reserved_name omits the table columns key, class, archived and fields, so those names still get the declare-it-under-fields advice
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
status_since: 2026-11-22
---

## Summary
`write::is_reserved_name` tests `frontmatter::RESERVED_KEYS` and `entry::RESERVED`. `schema::is_reserved_field_name` also reserves the table columns `key`, `class`, `archived` and `fields` (`TABLE_COLUMNS`), and `parse_schema` refuses to declare such a field with `FieldNameReserved`. So for those four names the write path (`apply_fields`, `render_entry`) still returns `WriteProblem::FieldUndeclared`, whose remedy says to declare the name under `fields` in the collection readme. That remedy cannot work. This is the same defect as bug [[2026-11-17-the-refusal-for-a-reserved-field-name-tells-the-agent-to-declare-it-under-fields]], for four more names.

## Symptom (Effect)
`doc(update, id=<entry>, patch={"extra": {"archived": "x"}})` is refused with "is not a writable field of this collection ... declare it under fields in the collection readme"; following that advice makes the readme fail to parse.

## Reproduction

Run in this session at `experiments`: `alter(&bare(), &[("key", Some(json!("x")))])` returned `[FieldUndeclared("key")]`, and the same for `class`, `archived` and `fields`; the reserved text did not list them.

## Environment
`experiments` at `2be6c8e30`.

## Root cause

Two predicates for one notion of reserved: `write::is_reserved_name` (entry names plus frontmatter keys) and `schema::is_reserved_field_name` (also the table columns). Read at `src/librarian/lifecycle/write.rs` and `schema.rs`, and measured by the failing test above.

## Evidence
The Opus review of commits `95990cf61`..`2be6c8e30` (session 4bbde027, 2026-11-19), ruling A. It also found that widening `is_reserved_name` to the schema predicate is NOT a safe drop-in:
- A hand-edited stray `archived:` key lands in `meta.fields`, and `validate_entry` flags it as `EntryProblem::FieldUndeclared`. Today the only tool route to repair it is a delete in `apply_fields`, which counts a carried undeclared key as known. With a global widening that delete would be refused as reserved and the repair route would be gone. `a_stray_undeclared_key_can_be_deleted` uses `"colour"`, so it would not catch this.
- `tools/event_create.rs:269` also uses `is_reserved_name`. A `field_patch` on a lifecycle entry for those four names is written today as a stray invalid key; a widening would refuse it with a remedy that does not fit.

## Hypotheses tried
N/A.

## Fix

`is_table_column` (`src/librarian/lifecycle/write.rs`) is asked when a field is SET, in `apply_fields` and in `new_entry`; the result is `FieldReserved`. A delete of a carried stray key of such a name stays allowed, so the repair route stays. `field_reserved_text` lists the columns. `is_reserved_name` is not widened, and `tools/event_create.rs:269` still uses it, so a `field_patch` on those four names is unchanged.

## Tests added

`a_table_column_name_is_reserved_when_set_on_either_write_path`, `a_stray_table_column_key_can_still_be_deleted` and `the_reserved_text_lists_the_table_columns` in `src/librarian/lifecycle/write/tests.rs`. A mutation that refuses the delete fails the second; one that drops the columns from the text fails the third.

## Workarounds
Do not set these four names through `doc(update)`; they are written by the write path.

## Resume

none. A `field_patch` event on a lifecycle entry for `key`, `class`, `archived` or `fields` (`tools/event_create.rs:269`) still writes a stray key; that call is not changed here.

## References
Bug [[2026-11-17-the-refusal-for-a-reserved-field-name-tells-the-agent-to-declare-it-under-fields]] (the fix for the other reserved names, `488573762`, `927396faa`).

## Fix provenance

- **SHA:** `b29cb4242` (`experiments`)
- **patch-id:** `d2547acdf6943a679fc9ca68d90089495bc74f6a`
