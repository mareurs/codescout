---
id: '6b48ebbadbf3753d'
kind: bug
status: mitigated
title: The append_entry retry hint promises adoption that some heading spellings never get
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-13
severity: low
unverified: STANDING No test shows a duplicate section actually written for the two shapes; the exceptions named in the remedy were read from `entry_sections` and the splice, not run.
---

# BUG: The append_entry retry hint promises adoption that some heading spellings never get

## Summary

After a partial write, the `RetryRule::Adopts` remedy tells the caller to retry with the same title, body and cites, and says the retry finds the section in the file and records it. `find_unrecorded_section` adopts only the server's own heading spelling, so three shapes of orphan section are not adopted and the retry writes a second section.

## Class fit

cluster/unclassified: a remedy text broader than the code it describes.

## Symptom (Effect)

A retry writes a duplicate entry instead of adopting the orphan when:

- the heading uses a hand-written `-` or `–` where the server writes the em dash (`link_scan::extract::def_re` accepts all three; `heading_number` in `catalog/dual_write.rs` accepts only the em dash);
- the caller's body contains a heading at or above the entry's level, so `entry_sections` bounds the section differently from what the splice wrote;
- the `anchor_heading` is deeper than the entry level, so it falls inside the section text.

## Reproduction

Not run. Stated by the Plan C1 Task 2 and its re-review from reading `entry_sections`, `def_re` and `heading_number`; the doc of `find_unrecorded_section` lists the three cases.

## Environment

The params path (`RetryRule::Adopts`); the prose path uses delete-first wording.

## Root cause

Adoption compares the section text the server would have written with the file's section; any shape the splice does not produce the same way is not matched. The remedy text does not name these exceptions.

## Evidence

Plan C1 Task 2 fix round 1 re-review (commit b950b627c); the doc comment of `find_unrecorded_section` in `src/librarian/catalog/dual_write.rs`.

## Hypotheses tried

None.

## Fix

The second option of the earlier text, the narrower remedy. The `RetryRule::Adopts` text now comes from `adopts_remedy` (`src/librarian/catalog/dual_write.rs`). It keeps the promise (do not delete, retry as is) and adds that the retry finds the section only if the body holds no heading at or above the entry's level and `anchor_heading` is not deeper than the entry's level; otherwise a second section is written under a new id, and the caller must delete the orphan first. The third shape of the earlier text, a hand-written `-` or `–` in the heading, cannot come from a server-written orphan, so the remedy does not name it; `find_unrecorded_section` still lists it in its own doc. `heading_number` was not widened. So the code adopts what it did before, and only the promise changed.

## Fix provenance

- **SHA:** `8eb218b6f` (`experiments`)
- **patch-id:** `d548dcb1eb8a36aee5d4cb87f09974f15ded6555`

## Tests added

`the_adoption_remedy_names_what_a_retry_does_not_adopt` in `src/librarian/catalog/dual_write.rs` pins the promise, both exceptions and the exit. It tests the text, not a duplicate written for the three shapes: no test writes one, as before. Measured 2026-11-16: the 4093 `librarian` tests pass and clippy with `-D warnings` is clean.

## Workarounds

Check the ledger for an orphan section before retrying after a failed append.

## Resume

Mitigated by `8eb218b6f` on 2026-11-16: the remedy no longer promises more than the code keeps. The root cause stands: adoption still matches only the server's own spelling and bounds. Widen `heading_number` and the section bounds in Plan D's reuse of the dual-write library if the duplicates are ever seen.

## References

- docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md
