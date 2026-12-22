---
kind: entry
status: fixed
title: cli_box test the_root_view_names_a_box_of_one_collection fails since 92052cbe4 shows box/collection names in the root view
closed: 2026-12-22
created: 2026-12-22
entry_kind: bug
log:
- '2026-12-22 open created codescout:573f11e1-9f1a-4d45-b171-51872b6604e4'
- '2026-12-22 open -> fixed codescout:573f11e1-9f1a-4d45-b171-51872b6604e4'
severity: low
status_since: 2026-12-22
---

**Symptom:** `cargo test --test cli_box` fails one test of 399: `the_root_view_names_a_box_of_one_collection_when_the_box_has_a_summary` panics at `tests/cli_box.rs:12669`. It asserts a line `  jots (ledger) 0 hot`; the root view prints `  notes/jots (ledger) 0 hot  Body.`.

**Cause:** `92052cbe4` (`fix(box): show <box>/<collection> for single-collection boxes and shadowed leaves`) changed the line in `src/cli/boxes/open.rs` and `names.rs` and added unit tests there; it did not touch `tests/cli_box.rs`.

**Fix shape:** S: expect `  notes/jots (ledger) 0 hot` in the test, if the new line is the wanted one.

**Seen:** 2026-12-22, branch `fix-agy-session-and-list-footer` from `81abd645d`; the branch does not change `open.rs` or `names.rs`. Not re-run on the base alone.

## Closed

Fixed on `experiments` by `598fe27a2` (patch-id `38d2e18321afe24183adc60b9fb74e0616e14161`): the assert now expects `notes/jots`. Arrives on this branch with the merge.
