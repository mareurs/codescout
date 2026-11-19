---
id: ab1812958958d04b
kind: bug
status: taken
title: 'BUG: parse_schema accepts a status word that the entry log cannot carry, so an entry in it can never be moved'
tags:
- cluster/unclassified
claimed_by: 4bbde027-1431-49b4-b1f0-30a54064c53c
opened: 2026-11-17
owner: marius
severity: low
---

# BUG: parse_schema accepts a status word that the entry log cannot carry, so an entry in it can never be moved

## Summary
A collection readme may declare a status word that contains `->`, has leading or trailing whitespace, or contains a newline. `parse_schema` accepts it. The entry-log grammar (`src/librarian/lifecycle/log.rs`) cannot carry such a word. An entry that reaches that status (by migration, which writes no log item, or by a hand edit) can then never leave it: every status write from it is refused with `StoredStatusNotLoggable`.

## Class fit
The schema check accepts a value that a later consumer of the same value refuses, so the failure appears far from the declaration; this unclassified fit is chosen over forcing a class, because the closest classes concern parameters and hints, not a schema word.

## Symptom (Effect)
After the entry-log branch merges, `doc(update)` of such an entry to any other status fails with `the entry's own status "a -> b" cannot be written to the entry log; edit the entry file by hand ...`. The entry is stuck until a person edits the file.

## Reproduction
1. A readme with `statuses: {open: open, "a -> b": open, done: terminal}`; `parse_schema` accepts it (test `a_status_the_grammar_cannot_carry_is_refused` in `src/librarian/lifecycle/write/tests.rs` builds one).
2. Render an entry in `a -> b` with `created_by: None` (a migrated entry), then `change_status` to `done`: refused with `StoredStatusNotLoggable`.

## Environment
Branch `feat/entry-log-20261117`. No readme in this repository declares such a word (grepped by the final reviewer). Another repository's readme might.

## Root cause
`parse_statuses` in `src/librarian/lifecycle/schema.rs` checks the class of each word and nothing about the characters of the word. The log grammar was added later and carries its own character rule in `carryable` (`src/librarian/lifecycle/log.rs`).

## Evidence
`src/librarian/lifecycle/schema.rs` `parse_statuses`; `src/librarian/lifecycle/log.rs` `carryable`; the final whole-branch review of the entry-log branch (2026-11-17).

## Hypotheses tried
N/A. Read at the code.

## Fix
Not done. Candidate: refuse such a status word in `parse_statuses` with a `SchemaError` that names the rule ("a status word has no `->`, no leading or trailing whitespace and no newline"), sharing one predicate with `carryable`. The newline case and the "both statuses unloggable" case of the entry-log branch then cannot be reached.

## Tests added
N/A. No fix yet.

## Workarounds
Do not declare such a word. For a stuck entry, edit the entry file by hand to a carryable status.

## Resume
Open. Not started. The schema contract belongs to the lifecycle line. Related: `docs/superpowers/plans/2026-11-17-entry-log.md`.

## References
`docs/superpowers/specs/2026-11-17-box-pattern-design.md` § Amendments from plan reconnaissance (item grammar).
