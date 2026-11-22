---
id: '3acd09d74c9816dc'
kind: bug
status: open
title: state_at seeds the past frontmatter from the current row, so a field no event patched shows its value of today
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-11-22
owner: marius
severity: low
unverified: 'no test was run and no affected field was observed: the cause is read from the code only'
---

# BUG: state_at seeds the past frontmatter from the current row

## Summary

`replay_state_at` (`src/librarian/tools/state_at.rs`) starts from `build_frontmatter_map(art)`, the artifact row as it is now, and then applies the `status_change` and `field_patch` events up to the cutoff. A field that changed after the cutoff, or that no event ever recorded (a hand edit, a body-level change, a field written by another path), shows its value of today in a result that claims to be the state at the cutoff.

## Class fit

The returned `frontmatter` is correct in the frame "now, with the events up to the cutoff laid over it", but its name and the tool (`state_at`) state the frame "as of the cutoff". It differs from other members because the two frames are mixed field by field inside one map, so a reader cannot tell which fields are historical.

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
