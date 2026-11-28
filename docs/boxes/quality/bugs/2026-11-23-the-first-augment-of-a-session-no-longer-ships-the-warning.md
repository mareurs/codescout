---
kind: entry
status: superseded
title: The first augment of a session no longer ships the warning that merge=true replaces the whole params collection
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
- '2026-11-28 open -> superseded codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
---

## Summary

A session's first `doc(action="augment")` call on a tracker path no longer ships the pre-write warning that `merge=true` replaces the WHOLE params collection. The first call ships the 1 KB `tracker-conventions` guide, which holds no augmentation text; `librarian` § Augmentation Lifecycle arrives with the second call. A session that merges a params array on its first augment can lose entries before it reads the warning. Affects flat trackers that keep entries in params (`failure_table`, `task_list`).

## Symptom

`doc(action="augment", id=<tracker>, merge=true, patch={params:{<collection>:[...]}})` as the first tracker-path call of a session replaces the collection with the patch array, with no warning shipped beforehand. The params live only in the local catalog, not in git, so the loss has no git recovery.

## Reproduction

The first call after a fresh session start, on a tracker path. `git rev-parse HEAD` of the merge that cut the guide: ce46d35ce.

## Root cause

The warning lived in a section of the old, section-declared `tracker-conventions` guide that the cut deleted (branch `feat/tracker-cut-20261123`, spec `docs/superpowers/specs/2026-11-23-one-tracker-model-design.md`). The guide is now one undeclared topic, so the first tracker-path call ships it whole and `librarian` § Augmentation Lifecycle ships on the next call (`the_first_augment_of_a_session_ships_the_small_guide_and_the_second_the_librarians_section`, `src/server.rs:18312`).

## Evidence

The same test pins both calls. The write itself reports after the fact: `augment` returns `entries_before`, `entries_after`, `entries_removed` and a `warning` when a `merge=true` write shrinks the collection (`src/librarian/tools/augment.rs:309-312`, test `merge_true_that_replaces_the_entry_collection_reports_entries_removed`, `:1052`).

## Fix

Accepted at the cut (ruling in the SDD ledger of the cut): the post-write warning is the guard. Options if it proves too weak: keep a one-sentence warning in the guide (about 200 B, past its 1,024 B bound), or refuse a shrinking `merge=true` unless `confirm=true`.

## Tests added

None beyond the test that pins the delay.

## Resume

Decide whether the post-write warning is enough once augmentation params are in use on a flat tracker; if a loss is ever reported, take the refuse-unless-confirmed option.

## Closed

The merge=true params replacement this warning guarded against can no longer happen: E7b-2 (1d7f14d37, 6a58f822f) refuses every params write (src/librarian/tools/augment.rs:235-240, params_refusal.rs).
