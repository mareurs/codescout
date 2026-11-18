---
id: d4c282f43169de50
kind: bug
status: open
title: '`find` orders by `updated_at` alone, so offset paging can repeat or skip rows that share a timestamp'
tags:
- cluster/truncated-window-ordered-by-the-wrong-key
opened: 2026-11-17
owner: marius
severity: medium
unverified: Read from code only. No paging run was made, and it is not known whether this SQLite build orders ties differently under different LIMIT/OFFSET values.
---

# BUG: `find`'s ordering has no tie-breaker, so offset paging can repeat or skip rows that share an `updated_at`

## Summary

`doc(action="find")` orders by `updated_at DESC` alone (`src/librarian/catalog/find.rs:28`). Two rows with the same `updated_at` have no defined relative order. When such rows straddle a page boundary, the order between two `LIMIT`/`OFFSET` queries is not guaranteed to match, so a paging caller (the Python `find_iter`, or a hand-paging agent) can see a row twice or never.

## Class fit

Truncated-window-ordered-by-the-wrong-key: the page is a window of an ordered result, and the ordering key is not unique, so the window edges are not stable between calls. It differs from the class's other members because the key is correct for display (newest first) and only fails as a paging key.

## Symptom (Effect)

Expected, not observed: a repeated or missing row when paging a catalog in which many rows share one `updated_at` (for example rows written by one batch reindex or one fork operation). SQLite's top-N sorter may order ties differently for different `LIMIT + OFFSET` values.

## Reproduction

Not run. Proposed: insert 20 rows with an identical `updated_at`, page with `limit=3` and compare the union of the pages with the 20 ids. Repeat with `limit=7`.

## Environment

`experiments` at `93416e385` (worktree `feat/script-runner-20261117`), read on 2026-11-17. Raised as an unverified risk by the re-review of the Python `find_iter` helper (plan 96b2221d75b930a4, Task 2).

## Root cause

`ORDER BY updated_at DESC` at `src/librarian/catalog/find.rs:28`, with `LIMIT`/`OFFSET` at `:28-30`. No second sort key.

## Evidence

Read from the code by the reviewer; nothing was run. Whether the installed SQLite orders ties differently under different `LIMIT + OFFSET` was not tested.

## Hypotheses tried

N/A.

## Fix

Not started. Candidate: `ORDER BY updated_at DESC, id`. `id` is the primary key, so the order becomes total. Check the query plan and that no index depends on the current order.

## Tests added

None. The bug is open.

## Workarounds

None needed unless many rows share an `updated_at`. A paging caller can compare the union of pages with the ids it expects.

## Resume

Run the reproduction first. If ties keep a stable order across limits on this SQLite build, record that and downgrade to a latent risk.

## References

- Bug 1e665fdadfd8bf4d (the `more_in_scope` frame bug found in the same review).
- `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (§ 5, `find_iter`).
