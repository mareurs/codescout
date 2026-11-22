---
kind: entry
status: fixed
title: a key in event.also_mutates or in a superseded_by target_artifact_id fails as a non-recoverable foreign-key error
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-22 open -> fixed codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
status_since: 2026-11-22
---

## Summary

`doc` accepts a key or `[[key]]` for `id`, `src_id` and `dst_id` (Plan E3). Two other places in `doc(event_create)` still take only a 16-hex id: `event.also_mutates` and the `target_artifact_id` of a `superseded_by` event payload. A key there reaches the database and fails with a raw `FOREIGN KEY constraint failed`, which is not a recoverable, input-driven error and names no field. Nothing resolves to a wrong document, and the transaction drops, so nothing is recorded.

## Symptom (Effect)

`doc(action="event_create", id="conventions", event={kind: "note", payload: {...}, also_mutates: ["tracker-x"]})` fails with a database error text about `FOREIGN KEY constraint failed` instead of a refusal that names `also_mutates` and says to pass a 16-hex id.

## Reproduction

Reproduced by the RED run of `a_refused_nested_key_names_its_field_and_leaves_no_audit_stamp` (`src/librarian/tools/doc_ref.rs`) on `52246e4a3`, before the fix: `doc(action="event_create", id="src", event={kind: "note", payload: {text: "x"}, also_mutates: ["dst", "nothing-has-this-key"]})` failed with `FOREIGN KEY constraint failed: Error code 787: constraint failed`, not a recoverable error. `a_key_in_also_mutates_resolves_to_the_document` and `a_key_in_a_superseded_by_target_resolves` showed the key passed through `resolve_doc_refs` unresolved.

## Environment

Branch `feat/e3-key-addressing-20261117` at `28503a5a5`; any session.

## Root cause

Confirmed: `resolve_doc_refs` (`src/librarian/tools/doc_ref.rs`) resolved only the top-level arguments that `key_fields(action)` lists, so the ids nested in the `event` object reached `event_create` as given, and a key there was written into `event_edges.dst_artifact_id` (or `artifact_link.dst_id`), which reference `artifact(id)`. Measured 2026-11-22 at `ae9549968` (experiments): the two reproducing tests failed with `FOREIGN KEY constraint failed: Error code 787` at the `event_edges` foreign key (`schema.sql:118`).

## Evidence

- `src/librarian/catalog/schema.sql:118` (read).
- Whole-branch review of Plan E3, finding M-3 (read-only review): "`event.also_mutates` and `superseded_by` `payload.target_artifact_id` give a non-recoverable FOREIGN KEY error".

## Hypotheses tried

None.

## Fix

Plan E4c-2 Task 6 (E4c2-R8). `resolve_doc_refs` has one action-specific branch beside `key_fields`: for `event_create`, `resolve_event_refs` resolves each string of `event.also_mutates[]` and, when `event.kind` is `superseded_by`, `event.payload.target_artifact_id`, with the same rules as `id` (a 16-hex id passes, a key or `[[key]]` resolves in the session's repository, everything else is refused with the correction). A refusal is led by the nested field (`event.also_mutates[1]`, `event.payload.target_artifact_id`), comes before the audit stamp, and leaves `args` unchanged. An `event` that is not an object, an `also_mutates` that is not an array, and an item or target that is not a non-empty string are left for the verb's own error. The `also_mutates` schema text and the CLI `--also-mutates` help say that each item takes a key.

The same bug was fixed independently on `experiments` (`fcf56da08`, helper `other_key_fields`, resolve not refuse). The merge of experiments `399f8f209` into integration kept the integration fix above (`resolve_event_refs`, which also carries `KeyUse` and the derived-read exemption) and dropped the experiments helper; the experiments tests were kept and pass against `resolve_event_refs`. The `artifact_id` spelling of `event_list` and `state_at`, which experiments fixed in `c4fb71ba5`, is resolved in the merged code by `id_aliases` beside `key_fields` (`src/librarian/tools/doc_ref.rs`), with the same derived-read exemption as `id`.

## Fix provenance

- **SHA:** `bc6f36511` (`feat/e4c2-contract-20261120`)
- **patch-id:** `85de461b36f61913291c4c8c0c50875448f8affe`
- **Also fixed on experiments:** `fcf56da08` (patch-id `c9c2703dd2062ef24aba22fd774ec33637aacf2d`) and `c4fb71ba5` (the `artifact_id` spelling); superseded by the integration fix in the merge of experiments `399f8f209` into integration.

## Tests added

In `src/librarian/tools/doc_ref.rs`:

- `a_key_in_also_mutates_resolves_to_the_document`: the resolver output, and a `mutates` edge to the right document through `doc`.
- `a_key_in_a_superseded_by_target_resolves`: the resolver output, the `supersedes` link through `doc`, and a `target_artifact_id` of another kind left as given.
- `a_refused_nested_key_names_its_field_and_leaves_no_audit_stamp`: four refusals led by the nested field; file, rows, audit rows, audit verb and events unchanged; `args` unchanged.
- `a_malformed_event_is_left_for_the_verbs_own_error`: malformed shapes left as they came, a well-formed sibling resolved, the verb's own refusals through `doc`.
- `the_no_project_refusal_names_the_cli_remedy_and_keeps_16_hex`: also for a nested field.
- From experiments (`fcf56da08`, `c4fb71ba5`), kept in the merge: `an_also_mutates_key_writes_the_same_edge_as_its_hex_id`, `a_superseded_by_target_key_writes_the_same_link_as_its_hex_id`, `an_unknown_nested_key_is_refused_by_field_name_and_records_nothing`, `a_key_in_artifact_id_answers_like_the_hex_id_for_event_list_and_state_at`, `an_unknown_key_in_artifact_id_is_refused_by_field_name`.

Mutations (each turned the named tests red, then reverted): dropping the `also_mutates` branch; resolving `target_artifact_id` for every event kind; reading `event` for every action.

## Workarounds

None needed after the fix. A 16-hex id stays valid in both fields.

## Resume

Fixed in Plan E4c-2 Task 6. The `artifact_id` side doors (the `state_at` alias and the `event_list` `or_insert`) had the same defect (entry `2026-11-22-event-list-with-a-document-key-in-artifact-id-answers-count`); they are resolved by `id_aliases` in the merged code. The `or_insert` of `event_list` is `id_as_artifact_id` in `src/librarian/tools/artifact.rs`: it keeps a given `artifact_id`, which is resolved too.

## References

- Plan: `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e3-key-addressing.md`
- Session log: `docs/trackers/artifact-identity-session-log.md` F-34, F-35
