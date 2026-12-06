---
kind: entry
status: fixed
title: state_at seeds the past frontmatter from the current row, so a field no event patched shows its value of today
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> mitigated codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-12-06 mitigated -> fixed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: low
status_since: 2026-12-06
unverified: 'RESOLVED: the cause was read and then confirmed by a test whose row holds the status the event left (the old test did not model that); the result now names the seeded fields. Not established: the values at the cutoff are still the row of today, so a reader who ignores the list gets the same wrong value; seeding from git at the cutoff commit is not built and not checked; how often a real artifact is affected is not measured; the CLI formatter in src/cli/format.rs does not print the new fields.'
---

## Summary

`replay_state_at` (`src/librarian/tools/state_at.rs`) starts from `build_frontmatter_map(art)`, the artifact row as it is now, and then applies the `status_change` and `field_patch` events up to the cutoff. A field that changed after the cutoff, or that no event ever recorded (a hand edit, a body-level change, a field written by another path), shows its value of today in a result that claims to be the state at the cutoff.

## Symptom (Effect)

`state_at` for a past commit or timestamp can show a title, tag or other field that the artifact only got later. The status is right only when every status change went through an event.

## Reproduction

Create an artifact, change its `title` with a plain file edit (no event), reindex, then `state_at` at a timestamp before the edit: the new title shows. Not run (see `unverified`).

## Environment

`experiments` at `9654e7d7f`; the same line (`build_frontmatter_map(art)`) is on `integration/identity-e4-e8-20261117` at `state_at.rs:92`.

## Root cause

The seed comment says it is a "fallback for un-patched fields". The fallback is today's value, and nothing in the result marks which fields came from it.

## Evidence

Code read 2026-11-22: `state_at.rs` L70-149.

## Hypotheses tried

N/A

## Fix

Marked, not corrected: `state_at` returns `seeded_from_current_row`, the fields of `frontmatter` that no event up to the cutoff set, and `workspace_state_at` returns `status_from_current_row` per entry (`src/librarian/tools/state_at.rs`, `workspace_state_at.rs`). The values are unchanged. A rewind by the `from` of a later event is not possible: a `status_change` payload may be `{"to":"fixed"}` with no `from`. Seeding from the file at the cutoff commit is not done: it serves a commit cutoff only, and nobody checked that the history walk allows it.

## Tests added

In `state_at.rs`: `a_status_changed_only_after_the_cutoff_is_named_as_taken_from_the_current_row` and `only_the_fields_no_event_set_by_the_cutoff_are_named_as_seeded`; in `workspace_state_at.rs`: `an_entry_says_when_its_status_is_the_value_of_the_current_row`. All three were red before the change, on assertions. Three mutations (status not noted, patched fields not noted, every field named) were each killed. The test `replay_status_change` passed before because its row holds `active` whatever the event says; the new tests give the row the status the event left, as production does.

## Workarounds

Trust only `status`, and only for artifacts whose status changes all went through events.

## Fix provenance

- **SHA:** 7dad0e1d0 (experiments)
- **patch-id:** 03cccd8046aa006b32f062af11ffe2a63679ebf2
- **SHA:** `f715f17bcc9a7989816493d572449b77a8e9e482` (`experiments`)
- **patch-id:** `915e8d71bb02cea360f3684a40e6c5b0ea40442b`
- **SHA:** `a56d679e166a3521500a21930c73a7838eaab393` (`experiments`)
- **patch-id:** `a0b31c15080851ac8b0b9225259a2d280608d738`

## Resume

Found while designing the box timeline (`docs/superpowers/specs/2026-11-22-box-timeline-design.md`). Not worked.

## References

- `src/librarian/tools/state_at.rs`, `src/librarian/catalog/artifact.rs` (`build_frontmatter_map`)

## Closed

Mitigated in 7dad0e1d0: the results name the fields taken from the current row; the values are not corrected.
