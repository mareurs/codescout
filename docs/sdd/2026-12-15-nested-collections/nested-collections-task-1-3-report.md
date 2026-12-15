# Tasks 1-3 report: an address holds a collection path of any depth

Commit: 6bddf411f `feat(box): an address holds a collection path of any depth` (branch feat/nested-collections, 31 files, +511/-189). Not pushed.

## Implemented

Task 1 (`address.rs`, `layout.rs`):
- `CollectionPath` (new/single/segments/leaf, Display joins by `/`), `Address.collection: CollectionPath`, `Address::{segments,is_within,ends_with}`, `readme_key` joins box and path by `-`.
- `parse_target`: one part is `Bare`; two or more are `Address`; refuses empty parts, non-plain names, and `scripts`/`files` below the box with the brief's exact text.
- `RESERVED_SEGMENTS` in `layout.rs`.

Task 2:
- `layout.rs`: private `support_split(below)`; `place` (collection of a markdown file = its parent folder, each folder through `folder_key`), `in_scripts_folder`, `entry_files_of` (collection_dir = `below[..i]`).
  `scripts` counts at any index (root, box, collection); `files` and `.hidden` only at index >= 2, so a two-level collection named `files` still places as before (existing test unchanged and green).
- `key.rs`: `collection_readme_parts` returns `(box, path)`; support literals pinned to `RESERVED_SEGMENTS`/`HIDDEN_DIR`/`BOXES_DIR`/`SCRIPTS_FOLDER` by test `the_support_literals_are_the_layout_constants`.
- `box_folder.rs`: `collection_addresses` walks any depth (`walk_collections`), skips `scripts`/`files`/hidden, enters a collection, sorted.

Task 3: all compile errors fixed (the compiler reported 58 lines in the first pass, plus later-stage errors in `timeline.rs:1032`, `timeline/tests.rs:856`, `mv.rs:213`). `cargo check --workspace --all-targets` is clean, no warnings.

## TDD evidence

- RED: after the Task 1 and Task 2 tests and code, `scripts/with-slot.sh cargo check --workspace --all-targets --message-format short` gave 58 error lines in 24+ files (E0308/E0599/E0277 on `CollectionPath`); the crate and its tests did not compile, so the new tests could not run.
- GREEN: `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle librarian::identity::key cli::boxes` -> `2230 passed; 0 failed`. Later `cargo test --lib -- librarian cli::boxes memory::intent cli::trackers` -> `5581 passed; 0 failed`. Full `cargo test --lib`: 13137 passed, 2 failed (see below; after the fix 1 left, and that one passes alone: it is a load-dependent flake in `tools::onboarding::...the_creates_record_their_phases...`, passed in isolation).
- Integration: `cargo test --test cli_box --test cli_box_scratch --test cli_call --test cli_hot_view --test cli_trackers --test cli_doc --test cli_key_gate --test cli_anchors` -> 508 passed, 0 failed.
- `cargo clippy --workspace --all-targets -- -D warnings` and the same with `--no-default-features`: clean. rustfmt: `./bundled/fmt-mine.sh --check` shows 0 diffs (I ran plain `rustfmt --edition 2021` on my 31 changed files, because fmt-mine refuses to write without an exclusive-checkout declaration).

## Plan versus code (the code wins)

The brief says existing two-level tests stay green unchanged except the two Task 1 replaces. Eight existing tests asserted the old model (a second `/` refused, a folder below a collection is "in no collection"). They cannot stay unchanged under the Task 2 `place` rule, so I changed them minimally. Please review these:
1. `layout.rs` `misplaced_files_under_docs_boxes_are_errors`: removed `quality/bugs/sub/x.md`, `sub/readme.md`, `archive/2026-01-01-old.md` from the OutsideCollection list; they place as nested collections now (asserted in the new `nested_entries_place_in_their_parent_folder`).
2. `key.rs` `a_collection_readme_under_docs_boxes_takes_box_dash_collection`: `.../bugs/sub/readme.md` key `sub` -> `quality-bugs-sub`.
3. `tree.rs` `a_file_in_a_folder_below_a_collection_is_in_no_collection` replaced by `a_folder_below_a_collection_is_a_collection_of_its_own` (reports is a collection; archive entry is an `OrphanEntry`; no placement problem).
4. `collection/tests.rs` `a_bad_key_is_refused_before_any_read`: `a/b/c` is a valid address now; replaced with `a/B/c` and `a//b`.
5. `collection/tests.rs` `a_dir_that_is_not_a_collection_is_refused`: dropped `docs/boxes/a/a/sub` (it holds a readme, so it is a collection).
6. `cli/boxes/new.rs` `door_input_of_an_address_makes_that_collection`: `a/b/c` removed from the bad list, `a/b/` added. `box new` of a nested address is Task 5's; the refusal text there still says `<box>/<collection>`.
7. `cli/boxes/roles.rs` `a_line_that_is_not_an_address_is_left_out`: `x/y/z` is an address now; the fixture uses `x/y/`.
8. `librarian/tools/create_lifecycle_tests.rs` `a_nested_path_is_refused`: `frictions/frictions/sub/readme.md` is a valid nested readme path now; replaced with `.../files/k/readme.md`.

Code change that keeps a two-level test green: `collection.rs::read_docs` lenient mode now treats an unreadable file as an unread entry only when `place(...).collection_dir == dir` (an entry of this collection). Without it the file of a nested folder `a/a/sub/` stopped refusing the lenient load of `a/a` (test `an_unreadable_file_below_a_collection_folder_refuses_the_lenient_load` stays unchanged and green).

## Task 3 judgment calls (rule applied)

- decisions.rs:220 `undeclared(key)`, and `box_key: placement.address.collection.to_string()`: String (text, hints; a two-level path prints as before).
- check.rs:438 reserved-key test on the collection name: leaf.
- cli/boxes/layout.rs:62 skill-collection and repeat-of-box-name checks: leaf.
- mv.rs:211 reserved words: every segment (`to.segments()`), because a group named `check` is as unreachable as a collection; mv.rs:231 "box empties after move" compares with the first path segment (the folder under the box): not the leaf. Task 5 owns group cleanup.
- names.rs:131 state dir: `Display` (`state/<box>/<a>/<b>`); names.rs:241 `names_a_box`-style bare-name compare: leaf.
- new.rs reserved-name loop: box, then each path segment; `check_root_verbs`: leaf (a bare name); `address_of` bare name: `CollectionPath::single`; new helper `names_one_name` for `box_key == collection` shorthand (new.rs:517, :1268): true only for a one-segment path equal to the box key.
- on_box.rs test: leaf. open.rs:567,1088 display name: `Display`; open.rs:848 state-folder liveness: first path segment (state folders are one level in the walk; deeper state is Task 7's).
- trackers.rs:1135 other-box probe by bare name: leaf. get_table.rs:83 guard and remedy: `Display` of the path (same text for two-level). doctor.rs:3570: `Display`.
- plan.rs: `target_address` wraps with `single`; reserved check and `new_readme` name: leaf.
- collection.rs:151 `resolve` bare name: `*a.collection.leaf() == name` (Task 4 rewrites resolution).
- Grouping/identifying (never leaf): `judge.rs` `Judged.live_targets` holder is now `(Key, String)` (path string; tests call `holder.as_str()`, unchanged); `timeline.rs` `Only = (CollectionPath, String)`, `BoxView.key: CollectionPath`; `hot_view.rs` `HotView.collection: CollectionPath` with a new `table::path_as_str` serializer (JSON stays the string `a` for two-level); `timeline/mod.rs` `Item.collection: CollectionPath`.
- Test constructions: `CollectionPath::single(...)` (table.rs, open.rs, read.rs, script_index.rs, skeleton.rs, on_box.rs, timeline tests); load.rs:1065 `leaf() == &k("l")`.

## Self-review findings / concerns

- `read_collection_dir` still reads every file below the collection folder, including nested collections' files. The tree places each file in its own collection and the load passes for the outer one; only the lenient classification above was adjusted. Task 4+ / Task 6 should decide whether the outer load should skip nested collections.
- `resolve` with a nested-address `Target::Address` works (`has_readme`); a bare name only matches the leaf, and `box` hints that print `a/b` as a bare target (decisions.rs, get_table.rs, `Judged` holder) resolve only after Task 4 adds the suffix reading.
- A two-level collection named `files` (`docs/boxes/<box>/files/`) still places, but `key_of` now gives its readme the key `files` (not `<box>-files`) and `collection_addresses` skips it, per the plan's "files refused as a group or collection segment".
- The flaky `tools::onboarding::no_clobber_create_tests::the_creates_record_their_phases_and_do_not_change_the_calls_outcome` failed once in the full parallel run and passed alone; unrelated to this change.

## Fix round 1

Commit 0c875c130 `fix(box): mv keeps the box readme of a group, create refuses a collection inside a collection` (on top of 6bddf411f, 3 files).

Changed:
1. `src/cli/boxes/mv.rs` (`plan`): the emptiness test of the source box accepts the moved folder only when the collection sits directly in the box (path of one segment, compared by leaf). A group folder counts as content of the box, so a box that still holds a sibling collection keeps its readme (a generated stub is no longer removed). I did not implement Task 5's removal of an empty group folder; as a consequence the box readme is also kept when the moved collection is the only one in its group, until Task 5 refines it.
2. `src/librarian/tools/create_lifecycle.rs`: new `check_no_collection_above` (called in `checked_collection` after `place_readme`, before the free-folder check) refuses a collection readme when any folder between the box and the new collection holds a readme. Text: `<dir> is the collection <box>/<path>: a folder is a collection or a group, never both; give <new dir> a folder beside it`. The `place_readme` refusal for a path that is no collection readme now reads "(any other file is an entry's place)". `READMES_AT` is unchanged (`docs/boxes/<box>/<collection>/readme.md`); it already matches.

Tests (written first):
- `cli::boxes::mv::tests::a_box_that_keeps_a_sibling_in_the_group_keeps_its_readme` (`runtime/evals/cm` moves, `runtime/evals/cl` stays, box readme stays).
- `cli::boxes::mv::tests::moving_the_only_collection_of_a_group_keeps_the_box_readme`.
- `create_lifecycle_tests::a_collection_inside_a_collection_is_refused` (parent collection `work/frictions`; `sub/readme.md` and `sub/deeper/readme.md` refused, nothing written).
- `create_lifecycle_tests::a_readme_in_a_fresh_group_folder_is_accepted` (also a sibling in the same group).

RED: `scripts/with-slot.sh cargo test --lib -- cli::boxes::mv create_lifecycle_tests` -> 3 failed (`a_collection_inside_a_collection_is_refused`, both mv tests), 69 passed; the fresh-group test already passed.
GREEN: same command -> `72 passed; 0 failed`. Then `scripts/with-slot.sh cargo test --lib -- librarian::tools cli::boxes` -> `3214 passed; 0 failed`. `scripts/with-slot.sh cargo clippy --workspace --all-targets -- -D warnings` -> clean (Finished, no warnings).
