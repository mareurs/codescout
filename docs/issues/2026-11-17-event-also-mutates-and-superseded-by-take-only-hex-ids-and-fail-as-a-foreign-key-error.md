---
id: '75cf05ec401150d3'
kind: bug
status: fixed
title: a key in event.also_mutates or in a superseded_by target_artifact_id fails as a non-recoverable foreign-key error
tags:
- cluster/unclassified
closed: 2026-11-20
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

Reproduced by the RED run of `a_refused_nested_key_names_its_field_and_leaves_no_audit_stamp` (`src/librarian/tools/doc_ref.rs`) on `52246e4a3`, before the fix: `doc(action="event_create", id="src", event={kind: "note", payload: {text: "x"}, also_mutates: ["dst", "nothing-has-this-key"]})` failed with `FOREIGN KEY constraint failed: Error code 787: constraint failed`, not a recoverable error. `a_key_in_also_mutates_resolves_to_the_document` and `a_key_in_a_superseded_by_target_resolves` showed the key passed through `resolve_doc_refs` unresolved.

## Environment

Branch `feat/e3-key-addressing-20261117` at `28503a5a5`; any session.

## Root cause

Confirmed: `resolve_doc_refs` (`src/librarian/tools/doc_ref.rs`) resolved only the top-level arguments that `key_fields(action)` lists, so the ids nested in the `event` object reached `event_create` as given, and a key there was written into `event_edges.dst_artifact_id` (or `artifact_link.dst_id`), which reference `artifact(id)`.

## Evidence

- `src/librarian/catalog/schema.sql:118` (read).
- Whole-branch review of Plan E3, finding M-3 (read-only review): "`event.also_mutates` and `superseded_by` `payload.target_artifact_id` give a non-recoverable FOREIGN KEY error".

## Hypotheses tried

None.

## Fix

Plan E4c-2 Task 6 (E4c2-R8). `resolve_doc_refs` has one action-specific branch beside `key_fields`: for `event_create`, `resolve_event_refs` resolves each string of `event.also_mutates[]` and, when `event.kind` is `superseded_by`, `event.payload.target_artifact_id`, with the same rules as `id` (a 16-hex id passes, a key or `[[key]]` resolves in the session's repository, everything else is refused with the correction). A refusal is led by the nested field (`event.also_mutates[1]`, `event.payload.target_artifact_id`), comes before the audit stamp, and leaves `args` unchanged. An `event` that is not an object, an `also_mutates` that is not an array, and an item or target that is not a non-empty string are left for the verb's own error. The `also_mutates` schema text and the CLI `--also-mutates` help say that each item takes a key.

## Fix provenance

- **SHA:** `bc6f36511` (`feat/e4c2-contract-20261120`)
- **patch-id:** `85de461b36f61913291c4c8c0c50875448f8affe`

## Tests added

In `src/librarian/tools/doc_ref.rs`:

- `a_key_in_also_mutates_resolves_to_the_document`: the resolver output, and a `mutates` edge to the right document through `doc`.
- `a_key_in_a_superseded_by_target_resolves`: the resolver output, the `supersedes` link through `doc`, and a `target_artifact_id` of another kind left as given.
- `a_refused_nested_key_names_its_field_and_leaves_no_audit_stamp`: four refusals led by the nested field; file, rows, audit rows, audit verb and events unchanged; `args` unchanged.
- `a_malformed_event_is_left_for_the_verbs_own_error`: malformed shapes left as they came, a well-formed sibling resolved, the verb's own refusals through `doc`.
- `the_no_project_refusal_names_the_cli_remedy_and_keeps_16_hex`: also for a nested field.

Mutations (each turned the named tests red, then reverted): dropping the `also_mutates` branch; resolving `target_artifact_id` for every event kind; reading `event` for every action.

## Workarounds

None needed after the fix. A 16-hex id stays valid in both fields.

## Resume

Fixed in Plan E4c-2 Task 6. Not checked in that pass: the `artifact_id` side doors (the `state_at` alias and the `event_list` `or_insert`), which `resolve_doc_refs` does not read.

## References

- Plan: `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e3-key-addressing.md`
- Session log: `docs/trackers/artifact-identity-session-log.md` F-34, F-35
