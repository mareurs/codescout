---
kind: entry
status: fixed
title: event_list with a document key in artifact_id answers count 0 although id=<key> and the hex id answer 1, and state_at answers artifact not found
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-11-22 open -> fixed codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
---

**Summary:** `doc(event_list)` and `doc(state_at)` resolve a document key only in `id`. The internal spelling `artifact_id` is not in `key_fields`, so a key there reaches the verb as a raw id. `event_list` answers an empty page (a false zero) and `state_at` answers `artifact not found: <key>` with no hint. A caller of the unadvertised `artifact_id` spelling is affected; the advertised `id` is fine.

**Symptom:** on 2026-11-22, tree `220fe113a`, one document with one event (`ba582a0491048f1d`, key `2026-11-22-a-key-in-event-also-mutates-or-in-a-superseded-by-target`):

```
event_list id=ba582a0491048f1d              -> "count":1
event_list id=<key>                         -> "count":1
event_list artifact_id=<key>                -> "count":0
state_at   artifact_id=conventions          -> {"ok":false,"error":"artifact not found: conventions"}
state_at   id=conventions                   -> {"ok":false,"error":"`id`: no catalogued document of this repository has the key `conventions`; ..."}
```

**Reproduction:** `codescout call doc '{"action":"event_list","artifact_id":"<a document key with events>"}'`, then the same with `"id"`. Tree `220fe113a`.

**Root cause:** `key_fields` (`src/librarian/tools/doc_ref.rs`) lists `id` for `event_list` and `state_at`, and no `artifact_id`. `id_as_artifact_id` (`src/librarian/tools/artifact.rs`) copies `id` into `artifact_id` with `entry(...).or_insert`, so an explicit `artifact_id` is kept as it came. `state_at::Args` reads `artifact_id` with `#[serde(alias = "id")]` (`src/librarian/tools/state_at.rs`). Measured by the five calls above; the code was read, not changed.

**Evidence:** the five outputs above, from `codescout call doc` on 2026-11-22.

**Fix:** `other_key_fields` (`src/librarian/tools/doc_ref.rs`, renamed from `nested_key_fields`) lists `/artifact_id` for `event_list` and `state_at`, so `resolve_doc_refs` resolves it by the rule `id` has, and an unknown key is refused by field name. Not added to `key_fields`: `the_actions_that_read_a_key_in_id_are_the_ones_the_schema_names` pins that list to the fields the schema advertises, and `artifact_id` is not advertised. In the merge of experiments `399f8f209` into integration, `other_key_fields` was dropped for integration's `resolve_event_refs`; the `artifact_id` rule moved to `id_aliases` beside `key_fields` in the same file, which also gives it `id`'s derived-read exemption (the action resolves it over the derived index through `with_subject`). The two tests of this fix are kept.

**Tests added:** `src/librarian/tools/doc_ref.rs`, module `tests`: `a_key_in_artifact_id_answers_like_the_hex_id_for_event_list_and_state_at` (red before the fix: `items: []` against one event) and `an_unknown_key_in_artifact_id_is_refused_by_field_name` (red before the fix: an empty page instead of a refusal).

**Resume:** none. Found while checking the two doors that the entry `2026-11-22-a-key-in-event-also-mutates-or-in-a-superseded-by-target` named as related.

## Fix provenance

- **SHA:** c4fb71ba5 (experiments)
- **patch-id:** 2ce091afadc787be3330fc3951b43c2744f5e732
