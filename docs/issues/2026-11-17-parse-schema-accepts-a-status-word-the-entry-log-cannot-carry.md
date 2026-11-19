---
id: ab1812958958d04b
kind: bug
status: fixed
title: 'BUG: parse_schema accepts a status word that the entry log cannot carry, so an entry in it can never be moved'
tags:
- cluster/unclassified
closed: 2026-11-19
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

Fixed on `experiments` in `95990cf61` (patch-id `3b9c213e1409`), with a text follow-up `927396faa` (`6d7c668dc3bd`) and a test follow-up `2be6c8e30` (`a9206aed2180`); gate green on the exact tree `2be6c8e30` (FMT, CLIPPY, LEAN, DEFAULT all 0), nothing pushed.

`parse_statuses` refuses every status word that fails `log::carryable`, with `SchemaError::Malformed { key: "statuses" }` naming the rule (`CARRYABLE_RULE`): not empty, no `->`, no leading or trailing whitespace, no newline. One predicate serves the schema and the log grammar; `carryable` now also refuses an interior newline (before, only the ends were trimmed). `StatusNotLoggable` and `StoredStatusNotLoggable` stay as defence: `StoredStatusNotLoggable` is still reachable for a hand-edited stored status, and both texts now name the whole rule.

Consequence, read in the code at review: a readme on disk that declares such a word now fails the whole collection (`collection_invalid` from the checks, every write to every entry refused), not only the entries in that status. After the word is renamed, entries that hold the old word become `StatusUndeclared` and need a hand edit. None of the four lifecycle readmes in this repo declares an affected word.

Not covered: an interior `\r`, `\t` or U+2028 in a status word still passes; the bug names only the newline.

## Tests added

- `schema::tests::a_status_word_the_entry_log_cannot_carry_is_refused_with_the_rule`: red first (an accepted schema made `unwrap_err` panic); each forbidden shape names the word and the rule.
- `write::tests::the_not_loggable_texts_name_the_whole_rule_including_the_newline`: red first (the texts lacked the rule).
- `checks::tests::display_escapes_control_characters_from_outside_text` keeps the word `a\nb` and expects two findings (`UnknownClass` and the new `Malformed`).
- Three write tests that built an odd schema through `parse_schema` now insert the word by hand, so the defensive branches stay covered.


## Fix provenance

- **SHA:** `95990cf61` (`experiments`)
- **patch-id:** `3b9c213e1409`

## Workarounds
Do not declare such a word. For a stuck entry, edit the entry file by hand to a carryable status.

## Resume
Open. Not started. The schema contract belongs to the lifecycle line. Related: `docs/superpowers/plans/2026-11-17-entry-log.md`.

## References
`docs/superpowers/specs/2026-11-17-box-pattern-design.md` § Amendments from plan reconnaissance (item grammar).
