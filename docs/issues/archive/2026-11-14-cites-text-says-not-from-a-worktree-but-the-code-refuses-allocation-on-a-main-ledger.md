---
id: a6f259bd8bc32a62
kind: bug
status: fixed
title: 'BUG: the `cites` schema text and the manual say "Not from a worktree", but the code refuses id allocation on a main ledger, not cites'
owners:
- marius
tags:
- cluster/doc-contradicted-by-code
- librarian
closed: 2026-11-16
opened: 2026-11-14
severity: low
unverified: STANDING That `cites` works end to end on a worktree-born ledger was not run; the new text says only that the refusal does not apply there.
---

# BUG: the `cites` schema text and the manual say "Not from a worktree", but the code refuses id allocation on a main ledger, not cites

## Summary
The `cites` parameter description ends "Not from a worktree." and `entry-citations.md` says "Not supported from a worktree checkout." The code does not refuse `cites` from a worktree. It refuses any `append_entry` id allocation on a main-checkout ledger or on a worktree shadow of one. A ledger born in the worktree is not refused.

## Class fit
cluster/doc-contradicted-by-code: the schema text and the manual state a rule of the `cites` feature, and the code enforces a different rule, one level up, on the allocation, with a different scope.

## Symptom (Effect)
A reader concludes that `cites` is unavailable in any worktree session. For a ledger born in the worktree the allocation guard does not fire, so `cites` is not blocked by the code there. The text also hides the real remedy: repeat the call with the main row's id and `workspace=<main root>`.

## Reproduction
Not run. Read path:
- `src/librarian/tools/artifact.rs:484`: the `cites` description ends "Not from a worktree."
- `docs/manual/src/concepts/entry-citations.md` line 137: "Not supported from a worktree checkout." Line 98 says the allocation refusal is "on the same grounds it refuses `cites`". The heading at line 96 is "From the main checkout only".
- `src/librarian/tools/append_entry.rs:100` `refuse_allocation_off_the_main_ledger`: refuses when the session is in a worktree and the row is a main-checkout artifact or the session's own shadow of one, and when the row has a worktree fork record. Its doc says a ledger born in the worktree "is neither, and has no main twin to collide with". The refusal text is "id allocation is not supported from a worktree checkout" and names `workspace=<main root>`.
- Test `append_with_cites_from_worktree_is_refused` cites the main tracker's own id and expects the allocation refusal, so the guard, not `cites`, is the source. Test `prose_allocation_is_allowed_on_a_worktree_born_ledger` shows allocation succeeding on a worktree-born ledger (that test passes no `cites`).

## Environment
experiments at fe5370c2f.

## Root cause
The sentence dates from when `cites` and the worktree guard were one change. The guard is on the allocation, for every `append_entry` call, and it has the worktree-born exception. The `cites` text and the manual kept the narrower, older claim.

## Evidence
See Reproduction. The Plan C1 review also noted that the manual heading "From the main checkout only" is broader than its sentence.

## Hypotheses tried
None. Found by the Plan C1 whole-branch review (N-6).

## Fix

The false sentence "Not from a worktree." was removed from the `cites` description in `src/librarian/tools/artifact.rs`. A first version replaced it with a longer sentence, and that grew the advertised tool surface by 73 characters over its budget (`tool_surface_under_budget` and `the_advertised_surface_is_net_neutral` failed). Nothing replaces it: the refusal text itself names the route (the main row's id and `workspace=<main root>`). In `docs/manual/src/concepts/entry-citations.md` the sentence "on the same grounds it refuses `cites`" is replaced by one that says a call with `cites` allocates an id like any other and has no rule of its own, and the closing "Not supported from a worktree checkout." now says the refusal is the id-allocation refusal and does not apply to a ledger born in the worktree. A grep over `src/`, `docs/manual/`, `docs/conventions/` and `.codescout/` finds no other copy of the sentence, except the `Pre-cut text` quotation in `docs/conventions/tracker-conventions-derivations.md`, which is history and was left.

## Fix provenance

- **SHA:** `29e93173a` (`experiments`)
- **patch-id:** `5362793ddd24e581f606303e0fabe186e17d44c0`
- **SHA:** `a36de09fc` (`experiments`, the schema text shortened to fit the budget)
- **patch-id:** `b0b6cc05abd9ba79edcfbea0bdd9a30142407ab6`

## Fix provenance

- **SHA:** `29e93173a` (`experiments`)
- **patch-id:** `5362793ddd24e581f606303e0fabe186e17d44c0`

## Tests added

N/A: the fix changes text only. Measured 2026-11-16: the two tool-surface budget tests pass after `a36de09fc`, and a full `cargo nextest run --workspace --features local-embed` shows only two failures that need `CODESCOUT_TEST_ONNX_DIR` (`codescout-embed` `from_dir_*`), which this change does not touch.

## Workarounds
Read the refusal text, which names the route.

## Resume

Fixed by `29e93173a`. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate.

## References
- `src/librarian/tools/artifact.rs` (`cites` schema, line 484)
- `src/librarian/tools/append_entry.rs` (`refuse_allocation_off_the_main_ledger`, tests above)
- `docs/manual/src/concepts/entry-citations.md` (lines 96-104, 137)
- `docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md`
