---
kind: entry
status: fixed
title: freshness reads Superseded only when superseded_by is the latest event, so any later event hides a supersession
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: medium
status_since: 2026-11-22
unverified: 'RESOLVED: the cause is the newest-event input, read in the code and reproduced by a test. Not run: the 5 live artifacts through a rebuilt binary.'
---

## Summary

`freshness::compute` (`src/librarian/freshness.rs`) returns `Freshness::Superseded` only when `latest_event_kind == Some("superseded_by")`. Its callers pass the kind of the newest event of the artifact. A `note`, `field_patch` or any other event written after the supersession therefore hides it, and the artifact reads `unknown`, `stale` or `fresh` again.

## Symptom (Effect)

`doc(get)` and `state_at` show a superseded artifact as not superseded once any later event exists. Measured 2026-11-22 on the live catalog (`~/.local/share/librarian/catalog.db`): 7 `superseded_by` events; 5 distinct artifacts have a later event of another kind, so their computed freshness is not `Superseded`.

## Reproduction

Run as a test in this session: a `superseded_by` event at time 5 and a `note` at time 7, then `state_at` at time 10 gave `freshness_at_as_of` `unknown`; the same for `doc(get)`.

## Environment

`experiments` at `9654e7d7f`; the same `compute` is on `integration/identity-e4-e8-20261117` (read with `git show`).

## Root cause

`freshness::compute` took the kind of the newest event, and each caller passed it: `get.rs`, `state_at.rs` (replay and now) and `workspace_state_at.rs`. A supersession was therefore visible only while it was the last event. Measured by the failing test above.

## Evidence

Code read 2026-11-22: `freshness.rs` L32-48, `state_at.rs` L70-149. SQL count above.

## Hypotheses tried

N/A

## Fix

`FreshnessInputs.latest_event_kind` is now `superseded: bool`. `get`, `state_at` (now) and `workspace_state_at` ask `events::has_kind(cat, id, "superseded_by")`; the replay sets it when it meets a `superseded_by` event up to the cutoff, by the kind and not by the payload. Decision made in this session: a supersession is permanent. No event in the model undoes it (a grep for revive and clear paths found none), so no event kind revives an artifact. If one is added later, it must clear the bool.

## Tests added

`a_later_event_does_not_hide_a_supersession` in `src/librarian/tools/state_at.rs` (at the cutoff and before it) and `get_reports_a_supersession_that_a_later_event_follows` in `src/librarian/tools/get.rs`. A mutation that drops the replay flag fails the first; one that passes `false` to `compute` in `get` fails the second. The suite `librarian::` has 4276 green tests.

## Workarounds

Read `supersession_chain` from `state_at` instead of `freshness`.

## Resume

none. The 5 artifacts counted in the live catalog now read `superseded` through `doc(get)`; not re-counted on a rebuilt binary.

## References

- `src/librarian/freshness.rs`, `src/librarian/tools/state_at.rs`, `src/librarian/tools/get.rs`

## Fix provenance

- **SHA:** `6ec445696` (`experiments`)
- **patch-id:** `42a5a5cb6f7ea08ffdf64ebd22f5872a05cf2fda`
