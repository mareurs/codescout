---
kind: entry
status: fixed
title: a key in event.also_mutates or in a superseded_by target_artifact_id fails as a non-recoverable foreign-key error
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
status_since: 2026-11-22
---

## Summary

`doc` accepts a key or `[[key]]` for `id`, `src_id` and `dst_id` (Plan E3). Two other places in `doc(event_create)` still take only a 16-hex id: `event.also_mutates` and the `target_artifact_id` of a `superseded_by` event payload. A key there reaches the database and fails with a raw `FOREIGN KEY constraint failed`, which is not a recoverable, input-driven error and names no field. Nothing resolves to a wrong document, and the transaction drops, so nothing is recorded.

## Symptom (Effect)

`doc(action="event_create", id="conventions", event={kind: "note", payload: {...}, also_mutates: ["tracker-x"]})` fails with a database error text about `FOREIGN KEY constraint failed` instead of a refusal that names `also_mutates` and says to pass a 16-hex id.

## Reproduction

Not run. From the whole-branch review of Plan E3 (read, not executed): the `event_edges` table declares `dst_artifact_id TEXT REFERENCES artifact(id)` (`src/librarian/catalog/schema.sql:118`, read by the controller), and the handler writes `also_mutates` and `target_artifact_id` values into it without resolving them (`src/librarian/tools/event_create.rs` about lines 505-592, per the review; not re-read by the controller). `foreign_keys` is on.

## Environment

Branch `feat/e3-key-addressing-20261117` at `28503a5a5`; any session.

## Root cause

`key_fields("event_create")` (`src/librarian/tools/doc_ref.rs`) listed only the top-level `id`, so `resolve_doc_refs` never read the document ids inside the `event` object. `resolve_doc_refs` runs at the door (`src/librarian/tools/artifact.rs`, before `flatten_event_args`), so the key went on to the `event_edges` foreign key (`schema.sql:118`) and failed there. Measured 2026-11-22 at `ae9549968`: the two reproducing tests failed with `FOREIGN KEY constraint failed: Error code 787`.

## Evidence

- `src/librarian/catalog/schema.sql:118` (read).
- Whole-branch review of Plan E3, finding M-3 (read-only review): "`event.also_mutates` and `superseded_by` `payload.target_artifact_id` give a non-recoverable FOREIGN KEY error".

## Hypotheses tried

None.

## Fix

`resolve_doc_refs` now also resolves, by the rule it applies to `id`, each entry of `event.also_mutates` and, for a `superseded_by` event, `event.payload.target_artifact_id` (`src/librarian/tools/doc_ref.rs`; the helper was `nested_key_fields` and is `other_key_fields` since `c4fb71ba5`, which also covers `artifact_id` of `event_list` and `state_at`). The first option of the earlier plan: resolve, not refuse. A hex id passes with no catalog read. A key that names no document is refused as a recoverable error led by the field (`event.also_mutates[1]`), and the refused call records nothing.

## Tests added

`src/librarian/tools/doc_ref.rs`, module `tests`:
- `an_also_mutates_key_writes_the_same_edge_as_its_hex_id` (`[[dst]]`, `dst` and the hex id give the same `mutates` edge). Red before the fix.
- `a_superseded_by_target_key_writes_the_same_link_as_its_hex_id`. Red before the fix.
- `an_unknown_nested_key_is_refused_by_field_name_and_records_nothing`.

## Workarounds

Pass the 16-hex id of the document in those two fields; `doc(find, rel_path=...)` returns it.

## Resume

None for the two fields of this entry. Checked 2026-11-22: the `artifact_id` spelling of `event_list` and `state_at` had the same defect and is fixed in `c4fb71ba5` (entry `2026-11-22-event-list-with-a-document-key-in-artifact-id-answers-count`). The `or_insert` of `event_list` is `id_as_artifact_id` in `src/librarian/tools/artifact.rs`: it keeps a given `artifact_id`, which is now resolved too.

## Fix provenance

- **SHA:** fcf56da08 (experiments)
- **patch-id:** c9c2703dd2062ef24aba22fd774ec33637aacf2d

## References

- Plan: `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e3-key-addressing.md`
- Session log: `docs/trackers/artifact-identity-session-log.md` F-34, F-35
