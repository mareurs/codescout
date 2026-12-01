---
id: '3f0dfd4524d7164f'
kind: bug
status: mitigated
title: Refusals and hints in the librarian write path still carry absolute paths and an artifact id
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-13
severity: low
unverified: STANDING The sweep covered the sites of the older list that are still present; no search for other refusal sites was made, no grep gate exists, and the caller's own artifact id still appears in some hints.
---

# BUG: Refusals and hints in the librarian write path still carry absolute paths and an artifact id

## Summary

Several agent-facing refusal texts in `src/librarian` name an absolute path, a link target, the repository root or an artifact id, against the rule that a refusal names a document by its grammar form or file name only. Plan C1 scrubs the paths it adds (`without_path` in `catalog/dual_write.rs`) but left the older texts, which are reachable only in races or rare states, or are unchanged old code.

## Class fit

cluster/unclassified: one rule (no path, hex id or row id in agent-facing text, spec G6) broken at several independent sites.

## Symptom (Effect)

A caller can read an absolute path, a link target or a 16-hex artifact id in a refusal. Sites seen by the Plan C1 reviews (line numbers are from the Plan C1 branch and may have moved):

- the symlink refusal names the link target (`util.rs` `refuse_write_through_symlink`, ~50-73); it reaches a caller through `write_entry_into_ledger` and the restore path;
- the outside-root refusal names the resolved path and the repository root (`util.rs` ~337-364);
- the read-door `verdict` refusal on a restore names `root_real` (`read_door.rs` ~283);
- `allocate_entry_id` texts use `{abs_path}` (`catalog/augmentation.rs` ~1784, ~1802, ~1815) and one params text uses `{path}` (~920);
- the "has no augmentation" refusal puts `artifact_id`, a 16-hex id in production, in its message (`augmentation.rs` ~850).

## Reproduction

The first three need a link or directory swap between a read and the following write, so they are race-only. The `augmentation.rs` texts are reachable by an `append_entry` against a ledger without a declared augmentation, or against an unreadable file. No test asserts their absence.

## Environment

Any session. Found by reading in the Plan C1 task reviews (Tasks 1, 2, 5).

## Root cause

The texts predate the "no path or id in refusals" rule, or embed a lower layer's error text unchanged. Plan C1 added `without_path` for the new code only.

## Evidence

Reviewer reports of Plan C1 Tasks 1, 2 and 5 (session scratch, not committed); the research doc `docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md` lists them under "Bugs".

## Hypotheses tried

None.

## Fix

Done 2026-11-16, for the absolute paths, link targets and repository roots (the sites of the earlier list that are still on `experiments`):

- `refuse_write_through_symlink` and `refuse_path_outside_root` (`src/librarian/util.rs`) name the document by `document_label` and no longer name the link target, the resolved path or the root.
- The read-door `verdict` (`src/librarian/read_door.rs`) says "it resolves outside the repository root" without the root.
- In `src/librarian/catalog/augmentation.rs`, the read refusals of `append_entry` and `allocate_entry_id`, the two `allocate_entry_id` declaration refusals and the `update_entry` snapshot write refusal use the label, and pass the lower layer's error text through `without_path`.

Not done:

- The `{artifact_id}` in `has no augmentation`, `unknown artifact` and in the hint `doc(action="update", id="…")`. The id there is the one the caller sent, and the hint needs it to be actionable, so I left it. If the rule is meant to cover that too, the hint would need another way to name the document.
- The grep gate over `src/librarian` refusal texts that the earlier text proposed. No gate exists, so a new `{abs_path}` can be added again.
- A sweep of refusal sites outside the list (this session did not search for them).

## Fix provenance

- **SHA:** `af4a996d1` (`experiments`)
- **patch-id:** `9794b2cc7a0cdf22297665c43f9b7ffbb6d12e9c`

## Tests added

`a_refusal_never_names_a_path_a_link_target_or_the_root` (`src/librarian/util.rs`, Unix) and `the_allocators_refusals_never_name_an_absolute_path` (`src/librarian/catalog/augmentation.rs`). Measured 2026-11-16: with the old texts put back, both fail and print the path they found; with the fix they pass. The 7434 tests that match `librarian` or `tools::` pass and clippy with `-D warnings` is clean. No existing test asserted the old texts. The read-door verdict and the `append_entry` and `update_entry` texts have no test of their own.

## Workarounds

None needed; the leak is information only.

## Resume

Mitigated by `af4a996d1` on 2026-11-16. What stays open: a grep gate that stops a new path from entering a refusal, and the choice about the caller's own artifact id in hints (see Fix). Reopen or file a new bug when either matters.

## References

- docs/superpowers/plans/2026-11-12-artifact-identity-plan-c1-dual-write-entries-and-sidecars.md
