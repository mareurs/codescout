---
kind: entry
status: fixed
title: The hot-view ambiguity test uses the default runtime box
anchors:
- src/cli/hot_view.rs sha256:17b537ea5824214610906c66fdd30dae3b8013d361a3ddf9c90c4b10109fa3ce
closed: 2026-11-27
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-27 open -> fixed codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
severity: low
status_since: 2026-11-27
---

## Summary

The gate's hot-view ambiguity test expects an ambiguity for a fixture that qualifies for the resolver's documented default-box preference.

## Symptom

<!-- audit-doc-refs:ignore-refs `docs/boxes/runtime/inbox` — an illustrative fixture collection, not a path of this repository -->
`cli::hot_view::tests::an_address_shows_its_collection_and_a_shared_bare_name_names_both` failed with expected exit `2`, actual exit `0`, and `hot view: inbox (docs/boxes/runtime/inbox)`. The preceding qualified `quality/inbox` call worked.

## Reproduction

<!-- audit-doc-refs:ignore-refs `docs/boxes/quality/inbox/readme.md` `docs/boxes/runtime/inbox/readme.md` — paths inside the test fixture, not of this repository -->

Run the exact test, or run `codescout hot-view inbox --project <fixture>` against a Git fixture with collection readmes at `docs/boxes/quality/inbox/readme.md` and `docs/boxes/runtime/inbox/readme.md`. Reproduced with the built binary and in both Rust lanes of the development gate on 2026-11-26/27. The same test failed in the gate before the no-shell-spawn formatter change.

## Root cause

`src/librarian/lifecycle/collection.rs` declares `DEFAULT_BOX = "runtime"`. Its `resolve` function explicitly returns the unique default-box match for an otherwise ambiguous bare name. The hot-view test declares both `quality/inbox` and `runtime/inbox`, then expects neither collection to win.

## Fix

Use two non-default box names in the ambiguity fixture. Keep a separate assertion for the documented default preference if that behavior needs coverage through the CLI.

## Tests added

None in this report. The existing `src/cli/hot_view.rs` regression verifies the addressed case and should exercise an actual ambiguity after its fixture is corrected.

## Resume

Verify both cases through the existing hot-view command and rerun the affected gate lanes.

## Closed

Fixed in `72ca49d60` (patch-id `a35e324068627e8858853b813ef7225b4499927e`): the test holds the name in `quality/inbox` and `work/inbox`, and `a_shared_bare_name_shows_the_runtime_collection` pins the default. The lean lane (14491 tests) passes with it. The cause was `DEFAULT_BOX = "runtime"` from `b1c84a0bf`; the rerun of `cli::boxes` and `librarian::lifecycle` after that commit did not include `cli::hot_view`.
