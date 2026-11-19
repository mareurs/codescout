---
id: '0c3f2e6c9392410e'
kind: bug
status: fixed
title: 'BUG: the refusal for a reserved field name tells the agent to declare it under fields, which cannot work'
tags:
- cluster/hint-composed-without-the-request
closed: 2026-11-19
opened: 2026-11-17
owner: marius
severity: low
unverified: the table columns key, class, archived and fields still get FieldUndeclared with the declare-it-under-fields advice (residual, filed as its own bug)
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

Fixed for the names this bug describes (the reserved entry names, `log` and the frontmatter keys) on `experiments` in `488573762` (patch-id `b20622162de9`) and `927396faa` (`6d7c668dc3bd`); gate green on the exact tree `2be6c8e30` (FMT, CLIPPY, LEAN, DEFAULT all 0), nothing pushed.

A new `WriteProblem::FieldReserved(String)` carries a text built by `field_reserved_text` from the two lists `is_reserved_name` reads (`frontmatter::RESERVED_KEYS` and `entry::RESERVED`). It is used at both sites where `is_reserved_name` fires (`apply_fields` and `render_entry`). The text names no tool, so it is true on the create path and for `log`: a reserved name is written by the write path (status, revisit_by, title, tags, valid) and cannot be set as a field.

Residual, not fixed here: `write::is_reserved_name` omits the table columns `key`, `class`, `archived` and `fields`, which `schema::is_reserved_field_name` also reserves. For those four names the write path still says `FieldUndeclared` with the declare-it-under-fields advice. Widening `is_reserved_name` to the schema predicate is not a safe drop-in: it would remove the only tool route that deletes a stray carried key, and it changes `tools/event_create.rs:269`. It is filed as its own bug.

## Tests added

- `a_reserved_name_refusal_names_the_reserved_set_and_never_advises_declaring_it`: both call sites, for `log`, `valid` and `status`; red first (the variant did not exist, then the old advice); it also requires that the text names no `doc(` tool call.
- The per-site tests (`a_reserved_key_is_refused_here` and its siblings) now expect `FieldReserved`.
- `every_problem_text_names_its_remedy` includes the new variant.


## Fix provenance

- **SHA:** `488573762` (`experiments`)
- **patch-id:** `b20622162de9`

## Workarounds
Do not follow the remedy for a reserved name. A bad `log` is repaired by editing the entry file by hand.

## Resume
Open. Not started. Related: the entry-log plan `docs/superpowers/plans/2026-11-17-entry-log.md`.

## References
`docs/superpowers/specs/2026-11-17-box-pattern-design.md` § Amendments from plan reconnaissance.
