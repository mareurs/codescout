---
id: '1e665fdadfd8bf4d'
kind: bug
status: open
title: '`find`''s `more_in_scope` undercounts by the main twins before the offset in a worktree session, so paging stops early'
tags:
- cluster/capped-result-presented-as-complete
opened: 2026-11-17
owner: marius
severity: medium
unverified: Derived from code and a model of the formula; no real worktree catalog was paged, so the early stop is inferred, not observed.
---

# BUG: `find`'s `more_in_scope` undercounts by the main twins before the offset in a worktree session, so paging stops early

## Summary

In a linked-worktree session, `doc(action="find")` drops the main twins of the worktree's shadow rows AFTER the SQL `limit`/`offset` ran. It then computes `hints.more_in_scope` from a total that is already reduced by all twins and an `offset` that still counts the twins before it. The hint therefore undercounts, and reaches 0 (so the hint is absent) while real rows remain. A caller that pages until the hint is absent loses rows without any signal.

## Class fit

Capped-result-presented-as-complete: a page is a capped window of the result, and the only signal that says "more remain" is absent while rows remain, so the last page looks like the whole set. It differs from the class's other members because the cap itself is honest; the wrong part is a count that mixes two frames (a post-dedup total against a raw SQL offset).

## Symptom (Effect)

Paging a worktree-session `find` with `offset` stops one or more pages early. Example (derived from the code, not run): 4 main twins sort first, then 8 real rows, `limit=5`. Page 1 (raw rows 1-5) returns 1 item and `more_in_scope` 7. Page 2 (raw rows 6-10) returns 5 items and `more_in_scope` = 8 - (5 + 5) = 0, so the hint is absent, and the last 2 real rows are never offered.

## Reproduction

Not run. Proposed: a unit test beside `more_in_scope_signals_capped_page` in `src/librarian/tools/find.rs` with a worktree-session context (see the Defect-2 regression test near line 2217 for how a worktree context and a shadow pair are built), twins sorted before the real rows, and `limit` smaller than the total. Page through with `offset` and compare the union of items with the real rows.

## Environment

`experiments` at `93416e385` (worktree `feat/script-runner-20261117`), read on 2026-11-17.

## Root cause

- `find::call` applies the SQL `limit`/`offset` (`src/librarian/tools/find.rs:1010-1016`), then `rows.retain(|it| !shadowed.contains(...))` (`:1048`). `deduped_main_ids` is every shadowed main id of the worktree, not only those on this page (`shadow_main_pairs`, `:1045-1053`).
- `build_hints` (`:262-304`) takes `here` (a raw scope COUNT), subtracts every deduped main id that is in scope (`count_deduped_main_ids`), then computes `shown_through = offset + returned_count`, where `offset` is the raw SQL offset and `returned_count` is `items.len()` after dedup.
- So `more_in_scope = (real remaining) - (twins sorted before the offset)`, clipped at 0 by `saturating_sub`. Rows are ordered `ORDER BY updated_at DESC` (`src/librarian/catalog/find.rs:28`), so twins can sort anywhere.
- The comment at `:279-290` states the aim ("`more_in_scope` reflects the post-dedup page") and it holds for the total, not for the offset.
- The Defect-2 regression (`find.rs` near `:2217`) pins "no spurious `more_in_scope` after dedup" for one page and does not model twins before an offset.

## Evidence

Read at the bytes on 2026-11-17: `find.rs:262-304`, `:1038-1060`, `:1240-1262`. The reviewer of the Python `find_iter` fix also modelled the arithmetic with a short script that copies the formula. No real catalog was queried.

## Hypotheses tried

N/A.

## Fix

Written on branch `feat/script-runner-20261117`, commit `9cfcb2e7d`, not merged into `experiments` yet. Close this bug with a `## Fix provenance` section after the merge. The test `worktree_paging_is_exact_when_main_twins_sort_before_the_real_rows` pins it. The approach taken: apply the twin exclusion before `limit`/`offset` (for example an AND-merged `id nin [...]` filter), so `offset`, the page and the total are all post-dedup, and `rows.retain` is no longer needed. The alternative (counting twins before the offset) needs an ordered query and is worse.

## Tests added

None. The bug is open.

## Workarounds

Do not page a worktree-session `find` by `more_in_scope` alone. Outside a linked worktree the signal is exact.

## Resume

Write the failing paging test first (twins before the offset). Keep the Defect-2 regression and `more_in_scope_signals_capped_page` green and unedited.

## References

- `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (the `find_iter` helper pages on this signal).
