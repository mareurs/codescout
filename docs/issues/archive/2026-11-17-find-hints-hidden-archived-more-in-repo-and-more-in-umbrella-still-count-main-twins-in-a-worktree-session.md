---
id: '3da0c4251d56a2b9'
kind: bug
status: fixed
title: '`find` hints `hidden_archived`, `more_in_repo` and `more_in_umbrella` still count main twins in a worktree session'
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
closed: 2026-11-20
opened: 2026-11-17
owner: marius
severity: low
unverified: 'more_in_umbrella and more_in_workspace use the same post-dedup closure as the counts the test reaches, but no test reaches them: the wt_ctx fixture has no umbrella and the branch needs a workspace config. catalog.total of a cold call is left raw on purpose (rows stored, a substrate check). A find from a worktree in the main checkout could not show the defect on 2026-11-20: that worktree has no rows of its own in the catalog.'
---

# BUG: `find` hints `hidden_archived`, `more_in_repo` and `more_in_umbrella` still count main twins in a worktree session

## Summary

In a linked-worktree session, `build_hints` subtracts the in-scope main twins from `here` but not from the other counts it reports. `hidden_archived`, `more_in_repo` and `more_in_umbrella` are computed from raw counts that still include the twins, so each over-reports by the number of in-scope twins. The cold-call `catalog.total` (from `catalog_summary(scoped_filter)`) also counts the twins.

## Class fit

Value-correct-in-a-frame-its-name-does-not-state: each number is a correct count of rows in one frame (raw rows, twins included) and is named as a count of what the caller can see. It differs from the class's other members because the one count that matters for paging (`more_in_scope`) was already moved to the post-dedup frame, so the hints disagree with each other.

## Symptom (Effect)

Expected, not observed: in a worktree session with shadows, `hidden_archived` can be positive when no archived row exists (the twins are counted as hidden), and `more_in_repo` / `more_in_umbrella` can name rows the caller can never be shown.

## Reproduction

Reproduced on 2026-11-20 by a test that was red before the fix: `worktree_hints_do_not_count_the_main_twin_a_shadow_replaces` (`src/librarian/tools/find.rs`). A worktree session (`wt_ctx`) with one main twin and the shadow that replaces it, no archived row, nothing outside the project: `find(scope="project")` answered `hidden_archived: 1` and `more_in_repo: 1`, with an `expand` entry for `scope="repo"` that would deliver no new row. A live `find` from a worktree of this checkout showed no difference between the two sessions (196 / 61 / 7 in both), because that worktree has no rows of its own in the catalog, so no twin exists to count.

## Environment

`experiments` at `93416e385` (worktree `feat/script-runner-20261117`), read on 2026-11-17. Observed by the re-review of the fix for bug [[2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session]]; it predates that fix.

## Root cause

`build_hints` in `src/librarian/tools/find.rs` (about `:245-330` and below) applies the `deduped_here` subtraction to `here` only.

## Evidence

Read from the code by the reviewer. Nothing was run.

## Hypotheses tried

N/A.

## Fix

`build_hints` counts through one closure, `post_dedup_count(filter, scope)`: the raw scope count minus the number of `deduped_main_ids` (every twin of the worktree) that the same filter and scope include. It is used for `here`, `in_repo`, `in_umbrella`, `in_workspace` and `with_archived` (status clause stripped, so the twin of an archived shadow is taken off too). `catalog_summary` is left raw: its `total` counts the rows stored.

## Tests added

`worktree_hints_do_not_count_the_main_twin_a_shadow_replaces`, beside `worktree_paging_is_exact_when_main_twins_sort_before_the_real_rows`. Red before, green after; 363 find, worktree, overlay and hints tests pass; the full nextest run passes. Mutations killed: `with_archived` and `in_repo` turned back to raw counts.

## Fix provenance

- **SHA:** `355f8b0a1` (`experiments`)
- **patch-id:** `064f9daabbd2`

## Workarounds

Read these three hints with the twin count in mind in a worktree session. `more_in_scope` is exact after the fix for bug [[2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session]].

## Resume

Write the failing hint test first, beside `worktree_paging_is_exact_when_main_twins_sort_before_the_real_rows` in `src/librarian/tools/find.rs`.

## References

- Bug [[2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session]].
