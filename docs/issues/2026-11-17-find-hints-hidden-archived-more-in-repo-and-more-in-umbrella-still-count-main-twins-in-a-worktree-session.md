---
id: '3da0c4251d56a2b9'
kind: bug
status: open
title: '`find` hints `hidden_archived`, `more_in_repo` and `more_in_umbrella` still count main twins in a worktree session'
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-11-17
owner: marius
severity: low
unverified: Read from code only. No find call was run in a worktree session, so the over-reporting is inferred, not observed.
---

# BUG: `find` hints `hidden_archived`, `more_in_repo` and `more_in_umbrella` still count main twins in a worktree session

## Summary

In a linked-worktree session, `build_hints` subtracts the in-scope main twins from `here` but not from the other counts it reports. `hidden_archived`, `more_in_repo` and `more_in_umbrella` are computed from raw counts that still include the twins, so each over-reports by the number of in-scope twins. The cold-call `catalog.total` (from `catalog_summary(scoped_filter)`) also counts the twins.

## Class fit

Value-correct-in-a-frame-its-name-does-not-state: each number is a correct count of rows in one frame (raw rows, twins included) and is named as a count of what the caller can see. It differs from the class's other members because the one count that matters for paging (`more_in_scope`) was already moved to the post-dedup frame, so the hints disagree with each other.

## Symptom (Effect)

Expected, not observed: in a worktree session with shadows, `hidden_archived` can be positive when no archived row exists (the twins are counted as hidden), and `more_in_repo` / `more_in_umbrella` can name rows the caller can never be shown.

## Reproduction

Not run. Proposed: in a worktree-session context with one shadow pair and no archived rows, call `find` and read `hints`.

## Environment

`experiments` at `93416e385` (worktree `feat/script-runner-20261117`), read on 2026-11-17. Observed by the re-review of the fix for bug 1e665fdadfd8bf4d; it predates that fix.

## Root cause

`build_hints` in `src/librarian/tools/find.rs` (about `:245-330` and below) applies the `deduped_here` subtraction to `here` only.

## Evidence

Read from the code by the reviewer. Nothing was run.

## Hypotheses tried

N/A.

## Fix

Not started. Apply the same twin exclusion (or subtraction) to the other counts, and to `catalog_summary`, so every number is in the post-dedup frame.

## Tests added

None. The bug is open.

## Workarounds

Read these three hints with the twin count in mind in a worktree session. `more_in_scope` is exact after the fix for bug 1e665fdadfd8bf4d.

## Resume

Write the failing hint test first, beside `worktree_paging_is_exact_when_main_twins_sort_before_the_real_rows` in `src/librarian/tools/find.rs`.

## References

- Bug 1e665fdadfd8bf4d.
