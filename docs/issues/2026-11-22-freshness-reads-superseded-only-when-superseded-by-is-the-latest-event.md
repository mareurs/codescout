---
id: '7764f8e298e0a0d4'
kind: bug
status: open
title: freshness reads Superseded only when superseded_by is the latest event, so any later event hides a supersession
tags:
- cluster/selector-narrower-than-its-population
opened: 2026-11-22
owner: marius
severity: medium
unverified: 'no test was run: the cause is read from the code, and the 5 affected artifacts are counted by SQL on the live catalog, not shown through doc(get)'
---

# BUG: freshness reads Superseded only when superseded_by is the latest event

## Summary

`freshness::compute` (`src/librarian/freshness.rs`) returns `Freshness::Superseded` only when `latest_event_kind == Some("superseded_by")`. Its callers pass the kind of the newest event of the artifact. A `note`, `field_patch` or any other event written after the supersession therefore hides it, and the artifact reads `unknown`, `stale` or `fresh` again.

## Class fit

The selector is the one newest event, while the property it decides (has this artifact been superseded?) belongs to the whole event population of the artifact. An older `superseded_by` stays true after a newer note, but the selector cannot see it. It differs from the other members because the narrowing is in time order, not in a scope filter or a page.

## Symptom (Effect)

`doc(get)` and `state_at` show a superseded artifact as not superseded once any later event exists. Measured 2026-11-22 on the live catalog (`~/.local/share/librarian/catalog.db`): 7 `superseded_by` events; 5 distinct artifacts have a later event of another kind, so their computed freshness is not `Superseded`.

## Reproduction

Record `superseded_by` on an artifact, then a `note` on the same artifact, then `doc(get)`: `freshness` is not `superseded`. Not run as a test (see `unverified`).

## Environment

`experiments` at `9654e7d7f`; the same `compute` is on `integration/identity-e4-e8-20261117` (read with `git show`).

## Root cause

`replay_state_at` (`src/librarian/tools/state_at.rs`) sets `latest_kind` to the kind of each event in turn and passes the last one; `compute` checks only that value. The `superseded_by` value is kept in `superseded_by` and `supersession_chain`, but `compute` never receives it.

## Evidence

Code read 2026-11-22: `freshness.rs` L32-48, `state_at.rs` L70-149. SQL count above.

## Hypotheses tried

N/A

## Fix

Unknown — under investigation. A likely shape: pass "superseded at any time up to the cutoff" to `compute`, not the latest kind. Decide first whether any event kind (a `reviewed`?) is meant to revive a superseded artifact.

## Tests added

None yet.

## Workarounds

Read `supersession_chain` from `state_at` instead of `freshness`.

## Resume

Found while designing the box timeline (`docs/superpowers/specs/2026-11-22-box-timeline-design.md`, session log [[box-timeline-session-log]] W-1). Not worked.

## References

- `src/librarian/freshness.rs`, `src/librarian/tools/state_at.rs`, `src/librarian/tools/get.rs`
