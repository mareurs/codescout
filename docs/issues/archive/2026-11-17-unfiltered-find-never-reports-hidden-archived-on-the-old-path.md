---
status: wontfix
opened: 2026-11-17
closed: 2026-12-08
severity: medium
owner: marius
related: ["3da0c4251d56a2b9"]
tags:
- cluster/capped-result-presented-as-complete
kind: bug
---

# BUG: an unfiltered `doc(find)` never reports `hidden_archived` on the old catalog's path

## Summary
`find` hides archived, superseded and retired rows by default and is meant to say how many it hid
(`hidden_archived`, with `include_archived_hint`). On the old catalog's path the count is always 0
for a call without a filter or shortcut, which is the most common shape, so every hidden row there
goes unreported.

## Class fit
This is [[ic-13-capped-result-presented-as-complete:IC-13]]: the page leaves out rows by a default rule (the archived-hide), and the signal that
tells the reader more rows exist is missing, so the page reads as complete. Unlike the
`more_in_scope` members of the class, the rows are left out by a status rule, not by `limit`.
The hint is computed, but from a filter that never loses its hide clause.

## Symptom (Effect)
`doc(action="find")` with no `filter`, `kind`, `status` or `augmented`, in a project that holds
archived documents, answers without `hidden_archived`. The same call with any filter, for example
`kind="spec"`, reports the count.

## Reproduction
1. Upsert into an old catalog one `active` row and one `archived` row, both in the project.
2. Call `find::call(ctx, json!({}))` on an `Absent` context.
3. `hints.hidden_archived` is absent. With `json!({"filter": {"kind": {"eq": "spec"}}})` it is 1
   (`defaults_hide_archived_when_filter_does_not_constrain_status` tests only the filtered shape).

Run on the old path on 2026-11-17 with a temporary test beside
`defaults_hide_archived_when_filter_does_not_constrain_status` (same fixture, `mk_ctx`), then
removed: `cold=null filtered=1`. The same function was also seen failing on the derived path: a
mutant that counted with `strip_status_clause(base)` left `hidden_archived` null on the cold call
(E4a Task 6, fix round 1).

## Environment
`src/librarian/tools/find.rs`, `build_hints` and `strip_status_clause`, on
`feat/e4a-derived-read-20261117` (and `experiments`, where the code is the same).

## Root cause
`build_hints` counts `with_archived` from `base.cloned().map(strip_status_clause)`.
`strip_status_clause` removes the `status nin [...]` clause only from an `And`. For a call without
a filter, `base` is the hide leaf itself (`combine_user_with_archived_hide` returns `hide` when the
user filter is `None`), and a non-`And` node comes back unchanged. So `with_archived == here` and
`hidden == 0`.

## Evidence
- `strip_status_clause` (find.rs): `if let FilterNode::And { and } = node { … } node`.
- `combine_user_with_archived_hide`: `None => hide`.
- Mutation run in E4a Task 6, fix round 1: `archived_documents_are_hidden_unless_asked_for` and
  `hidden_archived_counts_the_derived_documents` failed at their cold calls only.

## Hypotheses tried
N/A. The cause is read directly from the two functions.

## Fix
Count `with_archived` from the user filter before the hide is merged in (`user_filter` in
`find::call`), as the derived path does since E4a Task 6 (`unhidden_filter`,
`ArchivedCount::Hidden`), or make `strip_status_clause` return `None` for a bare hide leaf.

## Tests added
None yet. The fix needs a cold-call case beside
`defaults_hide_archived_when_filter_does_not_constrain_status`.

## Workarounds
Pass any filter (for example `kind`), or pass `include_archived=true` and count by status.

## Resume
Unstarted. E4a leaves the old path as it is; the derived path does not have the defect.

## References
- `src/librarian/tools/find.rs` (`build_hints`, `strip_status_clause`, `combine_user_with_archived_hide`)
- `docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md`

## Triage (2026-12-08)

The SQLite catalog reader described here was removed from `experiments` in `8d405469a`. The derived `doc(find)` counts hidden archived documents from the original filter and its unfiltered-call regression tests passed. Retained as a record of the retired path.
