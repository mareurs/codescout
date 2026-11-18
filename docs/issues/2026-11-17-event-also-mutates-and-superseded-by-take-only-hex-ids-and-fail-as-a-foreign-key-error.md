---
id: '75cf05ec401150d3'
kind: bug
status: open
title: a key in event.also_mutates or in a superseded_by target_artifact_id fails as a non-recoverable foreign-key error
tags:
- cluster/unclassified
opened: 2026-11-17
---

# BUG: a key in `event.also_mutates` or in a `superseded_by` payload's `target_artifact_id` fails as a non-recoverable foreign-key error

## Summary

`doc` accepts a key or `[[key]]` for `id`, `src_id` and `dst_id` (Plan E3). Two other places in `doc(event_create)` still take only a 16-hex id: `event.also_mutates` and the `target_artifact_id` of a `superseded_by` event payload. A key there reaches the database and fails with a raw `FOREIGN KEY constraint failed`, which is not a recoverable, input-driven error and names no field. Nothing resolves to a wrong document, and the transaction drops, so nothing is recorded.

## Class fit

No class in the roster fits: the nearest, an addressing scheme with no escape hatch, concerns a scheme that cannot express a case, and here the scheme exists but is applied to three fields and not to two sibling fields. Filed as unclassified rather than forced.

## Symptom (Effect)

`doc(action="event_create", id="conventions", event={kind: "note", payload: {...}, also_mutates: ["tracker-x"]})` fails with a database error text about `FOREIGN KEY constraint failed` instead of a refusal that names `also_mutates` and says to pass a 16-hex id.

## Reproduction

Not run. From the whole-branch review of Plan E3 (read, not executed): the `event_edges` table declares `dst_artifact_id TEXT REFERENCES artifact(id)` (`src/librarian/catalog/schema.sql:118`, read by the controller), and the handler writes `also_mutates` and `target_artifact_id` values into it without resolving them (`src/librarian/tools/event_create.rs` about lines 505-592, per the review; not re-read by the controller). `foreign_keys` is on.

## Environment

Branch `feat/e3-key-addressing-20261117` at `28503a5a5`; any session.

## Root cause

Unknown — under investigation. Hypothesis: `resolve_doc_refs` (`src/librarian/tools/doc_ref.rs`) resolves only the top-level arguments that `key_fields(action)` lists, so ids nested in the `event` object are outside it.

## Evidence

- `src/librarian/catalog/schema.sql:118` (read).
- Whole-branch review of Plan E3, finding M-3 (read-only review): "`event.also_mutates` and `superseded_by` `payload.target_artifact_id` give a non-recoverable FOREIGN KEY error".

## Hypotheses tried

None.

## Fix

Open. Two options: resolve those nested fields in `resolve_doc_refs` with the same rules as `id`, or refuse a non-hex value there with a recoverable error that names the field. The first is consistent with the schema text; the second is smaller.

## Tests added

N/A — not fixed.

## Workarounds

Pass the 16-hex id of the document in those two fields; `doc(find, rel_path=...)` returns it.

## Resume

Reproduce with a tool call first, then choose the fix. The `artifact_id` side doors (the `state_at` alias and the `event_list` `or_insert`) are related and unadvertised; check them in the same pass.

## References

- Plan: `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e3-key-addressing.md`
- Session log: `docs/trackers/artifact-identity-session-log.md` F-34, F-35
