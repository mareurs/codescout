---
kind: entry
status: open
title: state_at seeds the past frontmatter from the current row, so a field no event patched shows its value of today
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'no test was run and no affected field was observed: the cause is read from the code only'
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

Unknown. Options: mark each field as replayed or seeded in the result; or seed from the file at the cutoff commit (git), which the derived index's history walk may already allow.

## Tests added

None yet.

## Workarounds

Trust only `status`, and only for artifacts whose status changes all went through events.

## Resume

Found while designing the box timeline (`docs/superpowers/specs/2026-11-22-box-timeline-design.md`). Not worked.

## References

- `src/librarian/tools/state_at.rs`, `src/librarian/catalog/artifact.rs` (`build_frontmatter_map`)
