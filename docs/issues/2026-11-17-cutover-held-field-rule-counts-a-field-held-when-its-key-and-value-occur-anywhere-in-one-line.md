---
id: '5fb6548e80e7ad81'
kind: bug
status: open
title: Cutover held-field rule counts a params field as held when its key and value occur anywhere in one prose line, so a missing field is dropped with no report
tags:
- cluster/assertion-satisfiable-by-accident
opened: 2026-11-17
severity: low
unverified: 'Read, not run: the rule was read in src/librarian/cutover/entries.rs (`line_says`) and the false-hold inputs below were derived from it; no test was written that shows a field dropped. The size of the effect on the live catalog was not measured.'
---

## Observed

`missing_fields` in `src/librarian/cutover/entries.rs` decides which params fields of an existing entry the file does not hold. It calls `line_says` for each prose line of the section. For a key that appears in the line with exactly its own case, `line_says` holds the field when the line contains the key as text and, for a string value, contains the value as a plain substring. Nothing ties the value to the key: they only have to occur anywhere in the same line.

## Inputs that count as held and are not

- Entry field `next: "x"`; prose line `next steps: fix the index`. The key `next` and the value `x` (inside `index`) both occur in the line, so the field counts as held.
- Entry field `severity: "high"`; prose line `severity: highest`. The value `high` is a substring of `highest`.
- Entry field `status: "open"`; prose line `status: reopened`, with the key in the same case.

(The branch `cutover-fields-20261117` added a second rule, for a key that differs in case: the value must then be a whole word. That rule does not apply to an exact-case key; the branch kept the old rule for it.)

## Why it matters

A field that counts as held is not written into the entry's `params-entry` block. When `trackers apply` then deletes the source file, the old catalog value is gone. The cutover reports nothing for it, because the entry is `already exported`.

## Not measured

How many of the 2036 strictly missing fields on the live catalog (`docs/research/2026-11-16-cutover-dry-run-on-the-live-catalog.md` § Cutover change measured) were wrongly held by this rule. The probe in `.superpowers/sdd/2026-11-16-cutover-dry-run/` can be extended to count them.

## Possible fix

Hold a field only when the value stands as a whole word on a line, for every key, or when the line has the shape `key: value` or `**Key:** value`. Either choice makes more fields count as missing, so more blocks are written. The plan `docs/superpowers/plans/2026-11-17-cutover-fields-into-existing-sections.md` P-3 kept the old rule for an exact-case key on purpose, so a change belongs in a new plan with a measurement first.

## Class fit

The held check is an assertion that the file holds the field, and a line that merely contains both strings satisfies it by accident, like the other members of the class that a check passes for the wrong reason.
