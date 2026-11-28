---
kind: entry
status: open
title: A plain doc create with a rel_path into a collection folder writes an entry without entry_mode, so no lifecycle check and no ref gate runs
anchors:
- src/librarian/tools/create.rs sha256:f0ca9554505c4897c5eb55c89210a7529426e2b953e8325305d2350946f4bd1e
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
severity: low
status_since: 2026-11-28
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

Route or refuse by path, as `update` does: a plain create whose `rel_path` places as an entry is refused with the remedy `pass collection="<box>/<collection>" and no rel_path`, or is routed to `entry_mode`.

## Tests added

None; the probe was removed.

## Resume

Decide refuse or route, then add a test in `create_lifecycle_tests.rs` beside `entry_mode_refuses_a_ref_that_names_no_entry_and_writes_nothing`.
