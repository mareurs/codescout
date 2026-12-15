# Task 5 report: `box new` and `box mv` into a group

Status: DONE. Commit a03f01629 `feat(box): new and mv make and fill a group of collections` (branch feat/nested-collections).

## Implemented

- `src/cli/boxes/new.rs`
  - `readme_key_refusal(root, address, except)` (pub(super)): the one readme-key rule. Refuses with
    `"{address} has the readme key {key}, which {holder} already holds; choose another name"`; holder found through `collection_addresses`; `except` is the move source.
  - `make_box` calls it right after `check_box_is_free`, before any write (refusal carries `wrote: []`).
  - `NEW_USAGE` line for the explicit address says `<box>/<group>/<collection>, at any depth`.
  - `door_input` already ran the reserved-word check over every segment (Task 1-4); unchanged.
- `src/cli/boxes/mv.rs`
  - `plan`: refuses a destination below a collection (via `collection_above`); calls `new::readme_key_refusal(root, &to, Some(&from))` (the source is not a holder, so flat `harness/evals-cm` -> nested `harness/evals/cm` is allowed; the key is equal so no key rewrite is planned, which the existing `from.readme_key() == to.readme_key()` branch already did).
  - New `emptied_groups(root, from, to)`: group folders of the source path (deepest first) that hold only the path being moved. Stops at the first folder that holds anything else or cannot be read, and never counts a group the destination lies in (move within a group keeps the group).
  - `Plan.groups_removed`; `apply` removes them with `remove_dir` (non-empty is left alone) after the move and before the box stub; `render` prints `group <dir>: empty folder removed` and JSON `groups_removed`.
  - Reserved-word check over every segment of `to` already existed (loop over `to.segments()`); a test now pins it for a group segment.
  - `MV_USAGE` and module doc updated.
- `src/librarian/tools/create_lifecycle.rs`: extracted `pub(crate) fn collection_above(root, &Address) -> Option<Address>` out of `check_no_collection_above`, which now calls it with the same message. `box mv` reuses it (the door's rule, not a second one). `box new` needs nothing extra: `make_box` already runs `check_collection`, which runs `check_no_collection_above` before any write (test `new_refuses_a_collection_inside_a_collection` passes on that path).

## Box readme stub rule after a move (as decided in the brief)

The box counts as "empty after the move" when every entry in the box folder is `readme.md`, `__pycache__`, or the outermost folder of the moved path, and that outermost folder goes: either the moved collection sits directly in the box, or every group on the path is emptied (`groups_removed.len() + 1 == path length`). A group that keeps a sibling is not removed, so the box is not empty and keeps its readme (`a_box_that_keeps_a_sibling_in_the_group_keeps_its_readme`, unchanged). Moving the only collection of a group removes the group and, if the box readme is a generated stub, that stub too; a custom readme is kept (`box_kept`), as for a flat move.

## TDD

RED: `scripts/with-slot.sh cargo test --lib -- cli::boxes::new cli::boxes::mv` -> `70 passed; 6 failed`:
`new_refuses_a_readme_key_another_collection_holds` (the door said `the new collection ... has the key "harness-evals-cm", which docs/.../readme.md already has`, no holder address), `mv_out_of_a_group_removes_the_empty_group_folder`, `an_emptied_group_goes_and_a_box_with_other_content_stays`, `moving_the_only_collection_of_a_group_removes_the_group_and_the_box_stub`, `mv_refuses_a_readme_key_another_collection_holds`, `mv_refuses_a_destination_inside_a_collection`.
Already green before the change (guard tests): `new_makes_a_nested_collection`, `new_refuses_a_collection_inside_a_collection`, `mv_moves_a_flat_collection_into_a_group`, `a_move_within_its_group_keeps_the_group_folder`, `a_reserved_word_is_refused_as_a_group_of_the_destination`.

GREEN: same command -> `test result: ok. 76 passed; 0 failed`. `cargo test --lib -- cli::boxes librarian::tools::create` -> `1557 passed; 0 failed`. `cargo clippy --workspace --all-targets -- -D warnings` clean. `./bundled/fmt-mine.sh --check` clean (it refuses to format because of file attribution, so formatted with `rustfmt --edition 2021 --config skip_children=true` on the three files, then --check passed).

## Tests added

new.rs: `new_makes_a_nested_collection`, `new_refuses_a_readme_key_another_collection_holds`, `new_refuses_a_collection_inside_a_collection`.
mv.rs: `mv_moves_a_flat_collection_into_a_group` (readme, entries and `files/` move; address and path rewritten, `[[runtime-evals-cm:E-1]]` untouched), `mv_out_of_a_group_removes_the_empty_group_folder` (two groups deep; group with sibling stays; flat destination), `an_emptied_group_goes_and_a_box_with_other_content_stays`, `a_move_within_its_group_keeps_the_group_folder`, `mv_refuses_a_readme_key_another_collection_holds`, `mv_refuses_a_destination_inside_a_collection`, `a_reserved_word_is_refused_as_a_group_of_the_destination`.

## Existing test changed

`moving_the_only_collection_of_a_group_keeps_the_box_readme` -> renamed `moving_the_only_collection_of_a_group_removes_the_group_and_the_box_stub`; now asserts the dry run prints the group and box-stub removal lines and, after apply, `docs/boxes/runtime` is gone and the moved collection is at `codescout/evals/cm`. Reason: the brief's decision to judge the box by what remains once empty groups are removed. `a_box_that_keeps_a_sibling_in_the_group_keeps_its_readme` is unchanged and green.

## Plan versus code

- The plan's `address_of` change in new.rs was not needed: Tasks 1-4 already made `address_of` and `door_input` nested-aware.
- The plan says `box mv` has a collision check to ignore the source; there was none (only a `to.dir().exists()` check). I added the readme-key check (shared with `box new`) with the source excluded.
- The key refusal of `box new` is a pre-check ahead of the door's own `check_key` (which also refuses, but names a readme path, not a collection). Both stay: the door covers every other document key; the pre-check gives the plan's wording.
- Not in the plan: `mv` refuses a destination below a collection (needed, since a nested destination makes it reachable; also catches moving a collection into itself).

## Self-review / concerns

- Empty state folders `.codescout/box/state/<box>/<group>/` remain after a nested collection's state moves out; not removed (untracked, harmless). Could be a follow-up.
- A run that stops between the folder rename and the group removal cannot be finished by rerunning (the source no longer resolves), the same as the existing box-stub removal.
- `mv` `<to>` given as a bare box keeps the full path (`runtime/evals/cm` -> `codescout/evals/cm`); usage text says "keeps its path".
- `collection_addresses` is a disk walk per call; fine for a CLI call.
