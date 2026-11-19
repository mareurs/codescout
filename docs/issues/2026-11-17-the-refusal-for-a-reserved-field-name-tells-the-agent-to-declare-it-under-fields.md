---
id: '0c3f2e6c9392410e'
kind: bug
status: taken
title: 'BUG: the refusal for a reserved field name tells the agent to declare it under fields, which cannot work'
tags:
- cluster/hint-composed-without-the-request
claimed_by: 4bbde027-1431-49b4-b1f0-30a54064c53c
opened: 2026-11-17
owner: marius
severity: low
---

# BUG: the refusal for a reserved field name tells the agent to declare it under fields, which cannot work

## Summary
`write.rs` refuses a field name that is reserved with the same `WriteProblem::FieldUndeclared` text as an undeclared one: "is not a writable field of this collection; ... remove it, or declare it under fields in the collection readme". For a reserved name (the six older ones, and `log` since the entry-log branch) declaring it under `fields` is refused by `parse_schema` (`FieldNameReserved`), so the remedy cannot be followed.

## Class fit
The advice was composed from the shape of the refusal alone, without the request that caused it: the same text serves two different causes (an undeclared name, and a reserved name), and the remedy is right only for the first cause, which is the trait of a hint composed without the request.

## Symptom (Effect)
An agent that tries to repair a hand-damaged `log` through `doc(update)` with `extra: {"log": ...}` gets the advice to declare `log` under `fields` in the collection readme. Following it makes the collection readme fail to parse.

## Reproduction
1. In any lifecycle collection, `doc(action="update", id=<entry>, patch={"extra": {"log": null}})`.
2. The refusal says `field "log" is not a writable field of this collection; ...` and names the readme remedy.

## Environment
Branch `feat/entry-log-20261117` (the entry log). The six older reserved names (`entry_kind`, `status_since`, `created`, `closed`, `revisit_by`, `valid`) show the same text on `experiments`; this branch makes it likelier because `log` is the one an agent is most likely to try to repair.

## Root cause
`apply_fields` and `render_entry` in `src/librarian/lifecycle/write.rs` push `WriteProblem::FieldUndeclared(name)` for both `is_reserved_name(name)` and `!known`. One variant, one remedy, two causes. Found by the final whole-branch review of the entry-log branch.

## Evidence
`src/librarian/lifecycle/write.rs` `apply_fields` (the `is_reserved_name(name) || !known` check) and the variant text of `WriteProblem::FieldUndeclared`; `src/librarian/lifecycle/schema.rs` `is_reserved_field_name` and `SchemaError::FieldNameReserved`.

## Hypotheses tried
N/A. The cause is read at the code.

## Fix
Not done. Candidate: a separate `WriteProblem::FieldReserved(String)` with a remedy that names the reserved set ("a reserved name is written by the write path; use doc(update) status, revisit_by or title"), used where `is_reserved_name(name)` is true, with a test per call site.

## Tests added
N/A. No fix yet.

## Workarounds
Do not follow the remedy for a reserved name. A bad `log` is repaired by editing the entry file by hand.

## Resume
Open. Not started. Related: the entry-log plan `docs/superpowers/plans/2026-11-17-entry-log.md`.

## References
`docs/superpowers/specs/2026-11-17-box-pattern-design.md` § Amendments from plan reconnaissance.
