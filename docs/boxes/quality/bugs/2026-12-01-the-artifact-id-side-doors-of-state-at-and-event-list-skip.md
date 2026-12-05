---
kind: entry
status: fixed
title: 'the artifact_id side doors of state_at and event_list skip resolve_doc_refs: on the old path a key there is never resolved, so state_at refuses it and event_list silently returns no events'
closed: 2026-12-05
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-05 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
severity: low
status_since: 2026-12-05
unverified: Measured through Artifact::call in a unit-test fixture, not through the MCP server; whether the MCP layer refuses an unadvertised artifact_id before Artifact::call runs is not checked.
---

## Summary

`doc` resolves a key in `id` before any verb runs (`resolve_doc_refs`, which reads the fields `key_fields(action)` lists). Two actions also accept the same document under the unadvertised name `artifact_id`. `state_at` reads it through `#[serde(alias = "id")]`, and `event_list` through `id_as_artifact_id`, where an explicit `artifact_id` wins over `id`. On the old path (a project that is not opted in), a key there reaches the verb unresolved. `state_at` then refuses with `artifact not found: <key>`. `event_list` answers with an empty list and no error, which is a wrong answer that looks like a right one. On the derived path the verbs resolve it themselves (`with_subject`), so a key there works.

## Symptom (Effect)

Old path, fixture with `src.md` created through `doc(create)` (the timestamp is "now", so the document exists at the cutoff):

```
PROBE B1 state_at artifact_id key: Err(artifact not found: src)
PROBE B2 state_at id key: true
PROBE B3 event_list artifact_id key: Ok(Object {"items": Array [], "count": Number(0), "truncated": Bool(false)})
PROBE B4 event_list id key: ok=true events=3
PROBE B5 event_list id hex + artifact_id key: Ok(Object {"items": Array [], "count": Number(0), "truncated": Bool(false)})
PROBE B6 state_at both: Err(doc(action="state_at"): duplicate field `artifact_id` — hint: A parameter was given twice, or under two names (an alias counts as the same parameter). Send it once. ...)
```

The document had events: two were recorded on `src` earlier in the same fixture (a `note` and a `superseded_by`). `event_list` by `id="src"` succeeds (B4; its `events=3` counts substring matches of the text `a1` in the output, not events), while `event_list` by `artifact_id="src"` returns `count: 0`. In B5, the 16-hex `id` is discarded in favour of the unresolved `artifact_id`.

Derived path (opted-in fixture with `docs/plan.md`):

```
PROBE C1 derived state_at artifact_id key: ok=true None
PROBE C2 derived event_list artifact_id key: ok=true None
PROBE C3 derived event_list unknown key: Some(`id`: no committed or working-tree document of this checkout has the key `nothing-has-this-key`; doc(action="find") lists the keys)
```

On the derived path the key resolves. The refusal names `id`, not the `artifact_id` the caller sent.

## Reproduction

At `68853b56d` (branch `feat/e4c2-contract-20261120`), temporary tests in the `tests` module of `src/librarian/tools/doc_ref.rs`, removed after the run. They called `Artifact.call` with `{"action": "state_at", "artifact_id": "src", "timestamp": <now ms>}`, `{"action": "event_list", "artifact_id": "src"}`, and `{"action": "event_list", "id": <hex of src>, "artifact_id": "src"}` on `fixture()`, and the same `artifact_id` calls on `ctx_at(&root, &[], true)` over `opted_in(&[("docs/plan.md", "# Plan\n")])`.

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib zz_probe -- --nocapture --test-threads=1`.

## Environment

Linux; the unit-test harness (`TestToolContextBuilder`, in-memory catalog), through `Artifact::call`, not through the MCP server. Measured 2026-11-20.

## Root cause

- `key_fields` (`src/librarian/tools/doc_ref.rs:51-57`) lists `id` for `state_at` and `event_list`, and no other field. `resolve_doc_refs` reads only those fields.
- `state_at`: `#[serde(alias = "id")] pub artifact_id: String` (`src/librarian/tools/state_at.rs:162-163`). A call with `artifact_id` and no `id` parses, with the text as given.
- `event_list`: `id_as_artifact_id` (`src/librarian/tools/artifact.rs:79-85`) copies `id` into `artifact_id` with `or_insert`, so an `artifact_id` already present wins over `id`, even over an `id` that was resolved.
- `with_subject` (`src/librarian/tools/derived_read.rs:43-64`) returns `Read::OldCatalog(id as given)` when there is no derived checkout (`:49`), and otherwise resolves through `resolve_for_read(.., "id", ..)`. That is why the old path fails and the derived path works, and why the derived refusal says `id`.
- `event_create` has no such door: `flatten_event_args` overwrites `artifact_id` with the resolved `id` (`src/librarian/tools/artifact.rs:45`).

Measured 2026-11-20 with the probes above.

## Evidence

### The probe output

Quoted under Symptom.

### Where this was first recorded

The `## Resume` of bug [[2026-11-22-a-key-in-event-also-mutates-or-in-a-superseded-by-target]] (`docs/boxes/quality/bugs/2026-11-22-a-key-in-event-also-mutates-or-in-a-superseded-by-target.md`), now fixed, names these side doors as not checked.

## Hypotheses tried

1. **Hypothesis:** on the old path, a key in `artifact_id` reaches `state_at` and `event_list` unresolved. **Test:** probes B1, B3 and B5. **Verdict:** confirmed. **Evidence:** "The probe output".
2. **Hypothesis:** on the derived path, the key is resolved. **Test:** probes C1 and C2. **Verdict:** confirmed.

## Fix

Open. The plan that removes the field: no plan names it; owner unknown (the Plan E scout, `docs/research/2026-11-15-artifact-identity-plan-e-scout.md` § E5 and § E6, defines E5 as the search and reindex flip and E6 as the write flip, and neither names the `artifact_id` alias of `state_at` or `event_list`). Smaller options before then: list `artifact_id` beside `id` in `key_fields` for these two actions, or refuse `artifact_id` when it is given at the `doc` level. Either option needs `id_as_artifact_id`'s precedence (an explicit `artifact_id` over a resolved `id`) settled first.

## Tests added

N/A: not fixed. The probes above are the reproduction.

## Workarounds

Pass the document in `id`, which the schema advertises, not in `artifact_id`.

## Resume

Decide whether the `doc`-level `artifact_id` should be refused or resolved. Check whether the MCP schema validation refuses an unadvertised `artifact_id` before `Artifact::call` runs (not checked: the probes went through `Artifact::call` directly).

## References

- `src/librarian/tools/state_at.rs:162`, `src/librarian/tools/artifact.rs:79-85`, `src/librarian/tools/derived_read.rs:43-64`, `src/librarian/tools/doc_ref.rs:51-57`
- Found during E4c-2 Task 6 (the Task 6 report was in the git-ignored SDD workspace, removed after the landing; the facts are restated above).

## Closed

Gone with the old path (E8-5). state_at and event_list both resolve the key through with_subject on the derived index (state_at.rs, timeline.rs), so a key in artifact_id works, and an unknown one is refused instead of answering an empty list.

Evidence: a new test (see git log, test(librarian): event_list by artifact_id) lists the one event through artifact_id; replacing the subject with a constant makes it red.

Limits: state_at by artifact_id has no test (the fixture holds no commit history to cut at). The duplicate-field refusal when both id and artifact_id are sent (B6) was not re-measured. Not measured through the MCP server.
