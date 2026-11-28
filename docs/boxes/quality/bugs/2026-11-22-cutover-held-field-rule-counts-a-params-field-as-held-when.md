---
kind: entry
status: fixed
title: Cutover held-field rule counts a params field as held when its key and value occur anywhere in one prose line, so a missing field is dropped with no report
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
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


## Progress, 2026-11-17

The substring part is fixed: `line_says` now needs the value as a whole token for every key, so `severity: highest` no longer holds `high`, `status: reopened` no longer holds `open`, and `next steps: fix the index` no longer holds `x` (SHA `325a5844c` on `experiments`, landed by the merge `af59ac971`; patch-id `3ead49c9eabc08e234e67a09f6de345c7d7d73a7`). Test: `a_value_that_only_a_longer_word_contains_is_not_held` (`src/librarian/cutover/entries.rs`), which failed before the change.

Measured on the live catalog at `a66ee6aec`: no change. The plan reports are byte-identical, and `export` wrote the same 104 blocks and the same 433 files before and after (`docs/research/2026-11-16-cutover-dry-run-on-the-live-catalog.md`, section "Held rule: whole token for every key"). So the substring accident did not occur in the live data.

The bug stays open because the title still holds: a key and a value that stand far apart in one prose line still count as held (`next steps: ... x` holds `next: "x"`). Closing it needs the stricter line shape (`key: value` or `**Key:** value`). That would hold fewer fields, so it needs its own measurement on the live catalog first.

## Closed

Fixed in d815f0b0b (patch-id 17920cb18f98), 4490450cb (patch-id af9bf70377c9) on experiments: fix(cutover): a canonical [[key:TOKEN]] with a digit-led key is not reported as . Reviewed by an Opus reviewer by reading, and the commits passed the lean and default gate lanes and clippy.
