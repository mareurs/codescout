---
kind: entry
status: fixed
title: A plain doc create with a rel_path into a collection folder writes an entry without entry_mode, so no lifecycle check and no ref gate runs
anchors:
- src/librarian/tools/create.rs sha256:f0ca9554505c4897c5eb55c89210a7529426e2b953e8325305d2350946f4bd1e
closed: 2026-11-29
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-29 open -> landed codescout:anonymous'
- '2026-11-29 landed -> fixed codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
severity: low
status_since: 2026-11-29
---

## Summary

`doc(action="create")` without `collection` but with a `rel_path` inside a collection folder (`docs/boxes/<box>/<collection>/<name>.md`) takes the plain create path. The entry file is written without `entry_mode`, so none of its checks run: the schema of the readme, the key check, and the `ref` gate of part 3b (`refs::evaluate`). Who is affected: an agent that calls `doc(create)` by path instead of by `collection`; the box verbs and the `codescout box` command line always pass `collection` and are gated.

## Symptom

A probe test on the branch feat/ref-field-20261128 (removed after the run) got, for a ledger `d` whose field `case` is `{type: ref, to: cases}`:

```
PROBE: Ok(Object {"rel_path": String("docs/boxes/d/d/2026-11-02-probe.md"), "key": String("2026-11-02-probe")}) files=["2026-11-02-probe.md", "readme.md"]
```

for the call `{"rel_path": "docs/boxes/d/d/2026-11-02-probe.md", "kind": "entry", "title": "Probe", "body": "x\n", "extra": {"entry_kind": "decision", "case": "2026-11-09-nope"}}`. The same value through `collection: "d"` is refused.

## Reproduction

On feat/ref-field-20261128 at 1ec8d048c: in `src/librarian/tools/create_lifecycle_tests.rs`, build `ref_checkout()` and `mk_rowed_ctx`, then `call` the JSON above. It returns `Ok` and the file exists.

## Root cause

`src/librarian/tools/create.rs` `call`: `entry_mode` runs only when `a.collection.is_some()`; a `rel_path` that `layout::place` calls an entry (`Role::Entry`) is not routed to it or refused. `doc(update)` routes by path (`lifecycle_update::entry_update`), so the two actions disagree. Not measured beyond the probe.

## Evidence

The probe output above, run 2026-11-28.

## Fix

A plain create whose `rel_path` places as an entry is refused in `create::parse_args` (`refuse_entry_path`), with the remedy `pass collection="<box>/<collection>" and no rel_path`, as `update` routes by path. Refusing was chosen over routing to `entry_mode`: a call by path would then have two ways to name the same entry.

## Tests added

`src/librarian/tools/create.rs`: `a_plain_create_into_a_collection_folder_is_refused_with_the_collection_call`, `an_entry_call_by_path_without_a_body_gets_the_collection_refusal_first` (red with the refusal after the missing-field check) and `a_plain_create_elsewhere_passes_preflight` (a plan, a box readme and a collection readme stay plain creates). An Opus review found the placement correct and no caller of `create::call` that creates into a collection folder by path.

## Resume

Not covered, from that review: a plain create whose path places with an error (`docs/boxes/<box>/<collection>/archive/x.md`, a bad box key) is still written, and a plain create of a collection or box readme skips the checks of `collection_mode` and `box_mode`. File each if it recurs. Verify on `experiments` with the probe above, then close this entry `fixed`.

## Fix provenance

- **SHA:** `cd0eec7913c265a1db53199df53161df8f9c687e` (`experiments`)
- **patch-id:** `4de0cba586afb811655eb22d0895653d0bda73cb`

Decide refuse or route, then add a test in `create_lifecycle_tests.rs` beside `entry_mode_refuses_a_ref_that_names_no_entry_and_writes_nothing`.

## Closed

Verified on a debug build of experiments at 2739d90fd, 2026-11-29. A plain `doc create` with rel_path docs/boxes/quality/bugs/<file>.md is refused with the remedy `pass collection="quality/bugs" and no rel_path`, and no file is written. A plain create of docs/plans/<file>.md still succeeds. Fix cd0eec791, patch-id 4de0cba586af. 6816 lib tests pass (librarian::, cli::, tools::memory).
