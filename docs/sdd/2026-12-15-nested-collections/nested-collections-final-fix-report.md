# Final fix wave: nested collections (G1-G5)

Commit: ffb838011 `fix(box): nested collections reach the Python guards and helper, and a reserved folder is refused at the door` (one commit, on `feat/nested-collections`, worktree HEAD was 4e5ced410).

## G1 integration tests (verified, fixed)
- Both failures were real. (a) needle `docs/boxes/a-b/c/readme.md` became `which a-b/c already holds`; the guard (exit 2, one line, nothing written) is kept. (b) `l/l/l` became `l/l/` (still malformed multi-slash).
- grep of tests/ for "more than one '/'", "one '/'", two-segment assumptions: no other hit (only the two Python globs of G2).
- Ran after all changes: `scripts/with-slot.sh cargo test --test cli_box --test cli_call --test cli_hot_view --test cli_trackers --test cli_doc --test cli_key_gate --test cli_anchors --test cli_py`:
  3 + 374 (cli_box) + 61 + 36 + 4 + 1 + 92 + 13 passed, 0 failed. (Also ran before G2-G5: 492 passed with the G1 edits alone.)

## G2 Python discovery (verified, fixed)
- New helper `scripts/box_scripts_folders.py` (`scripts_folders(boxes)`): the root `scripts/`, then each box (except the box `scripts`) walked at any depth, entering every folder but hidden, `files`, `tests`, and not entering a `scripts` folder. Mirrors `walk_collections`.
- `scripts/python-tests.py` (imports it from its own folder, so fixture trees with `--root` still work), `tests/test_box_verbs_have_tests.py` and `tests/test_box_verbs_write_only_through_the_door.py` use it; the two local copies of `scripts_folders` are gone.
- Equality on this repo: discovered `scripts/` folders (both guards) and the verb-test set (the runner) written before and after the change: `diff` IDENTICAL (54 lines: folders for both guards plus the test files).
- Tests: `tests/test_box_scripts_folders.py` (nested fixture: `h/evals/cm/scripts` found; `h/evals/cm/files/k/scripts`, `scripts/tests/scripts`, `tests/scripts`, `.hidden/scripts`, `h/files/scripts`, `scripts/scripts`, a `scripts` file: not found; both guards see and flag a nested verb with no test and with `open(p, 'w')`); `tests/test_python_runner.py::test_the_light_lane_collects_a_test_inside_a_nested_collection`.
- RED: the guard test failed first (`assert [] == ['h/evals/cm/scripts/v.py']`); the runner test fails with the old runner (`git show HEAD:scripts/python-tests.py`, 1 failed) and passes with the new one.

## G3 Python helper (verified, fixed)
- Verified: `_target` accepted only `[A-Za-z0-9][A-Za-z0-9_.-]*` (no `/`), `_collections()` listed one level, docstrings said two parts.
- `src/cli/py/codescout.py`: `_target` accepts `[a-z0-9]+(-[a-z0-9]+)*` segments joined by `/` (the `Key::parse` rule: `is_canonical_name`, lowercase letters and digits with single `-`), none `files` or `scripts`; `_collections()` walks recursively (skips `files`, `scripts`, hidden; a collection is any folder with `readme.md`, a collection is still descended into); docstrings of `key()`, `box()`, `collection()`, `add()` updated.
- Behaviour change: a name with uppercase, `_` or `.` is now refused (the old regex accepted them; the binary refused them anyway). The hex16 refusal stays with the core.
- Tests in `tests/test_py_helper_module.py`: nested add and close, a collection verb naming a nested sibling and a sibling in its own box, the refusal hint listing nested collections (with support/hidden/readme-less folders skipped), 20 refusal cases. The old parametrization case `other/x` was removed (it is now a valid nested path).
- RED: 9 failed with the old code; GREEN: 147 passed.

## G4 reserved `files` folder (verified, fixed; not BLOCKED)
- Verified each claim: `place(docs/boxes/b/files/readme.md)` was `Ok(CollectionReadme, b/files)` (an existing test, `place_skips_the_files_and_hidden_folders_of_a_collection`, pinned it; I replaced that assertion with the new rule).
- `layout.rs`: new `PlacementError::ReservedSegment { rel_path, segment }`, raised by `place` when a path segment below the box (index 1 up to the parent folder) is `files` or `scripts`; new `reserved_text(segment)` = `a folder is named "files", a folder name reserved for a box's support files; use another name`. `scripts` at any index and `files` from index 2 are still support (`entry_files_of`, `in_scripts_folder` unchanged; `docs/boxes/scripts/**` and a box named `files` still work).
- Consumers: `tree.rs` display (`;` written `,`), `checks.rs` (`CollectionProblem::ReservedSegment`, one finding per file), `create_lifecycle.rs::place_readme` (one-remedy refusal text, so `doc create` of `b/files/readme.md` and `b/files/c/readme.md` is refused and writes nothing).
- `key.rs::collection_readme_parts`: SUPPORT rule aligned with `support_split` (`scripts` anywhere, `files` and `.hidden` from path index 1). `key_of(b/files/readme.md)` is now `b-files` (it was `files`), `b/files/c/readme.md` is `b-files-c`.
- `box check`'s `reserved_folders` (check.rs) walks the filesystem, not `place`: unaffected; its tests passed unchanged (`cargo test --lib -- cli::boxes ...`: 2516 passed).
- Tests: layout (`a_collection_folder_named_files_is_a_placement_error`, including `b/c/files/k/readme.md` still an entry file, `docs/boxes/scripts/tests/readme.md` and `b/scripts/c/readme.md` still `None`), checks (`a_collection_folder_named_files_is_a_reserved_name_finding`), door (`a_collection_folder_named_files_is_refused`), key (`a_first_level_files_folder_joins_the_readme_key_as_placement_reads_it`).
- RED by mutation (place check disabled, key rule restored to the old support list): all 4 new tests FAILED (`0 passed; 4 failed`); then restored, GREEN.

## G5 small ones (verified, fixed)
- `docs/boxes/scripts/measure.py`: newline restored before the `LEDGER_KEY` comment.
- `find docs/boxes/scripts -name readme.md` is empty, so the box `scripts` has no real collections. `collection_addresses` skips `SCRIPTS_FOLDER` as a box key (RED: with the fixture `docs/boxes/scripts/tests/fixtures/README.md` the list had `scripts/c` and `scripts/tests/fixtures`; GREEN after). `grown_boxes` skips `folders[0] == "scripts"` (test `test_the_root_verbs_folder_is_no_box_for_a_grown_from_line`, RED by removing the condition: 1 failed).
- Pin for the box-readme skip: `test_a_box_readme_with_a_grown_from_line_names_no_collection` (RED by removing `len(folders) < 2`: 1 failed).
- `src/cli/boxes/mod.rs` `find zebra`: `assert_eq!(out.code, 0, ...)` added.

## Totals and gates run
- `cargo test --lib` (whole): 13169 passed, 3 failed under load (`tools::symbol::references_settle_tests::first_call_on_a_server_that_never_settles...`, `tools::symbol::tests::check_callers_cannot_tell_when_candidates_exceed_the_cap`, `tools::onboarding::no_clobber_create_tests::the_creates_record_their_phases...`): all three pass when run alone (3 passed); unrelated LSP and onboarding tests, load flakiness in a 706 s run. After the G5 Rust edits: `cargo test --lib -- cli::boxes librarian::lifecycle librarian::identity librarian::tools::create`: 2516 passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean (default features only; the `--features local-embed` and `--no-default-features` variants were not run, the controller's gate does).
- `./bundled/fmt-mine.sh --check` refuses on file attribution; ran plain `rustfmt --edition 2021` on the touched Rust files (pre-commit `rustfmt --check (committed bytes)` Passed).
- `python3 scripts/python-tests.py --lane light`: 3461 passed, 7 skipped. The gate has no Python formatter or linter (no ruff/black in scripts/gate.sh).

## Incident worth knowing
Two `edit_code` calls in G3 went without `workspace=` and so hit the main checkout's `src/cli/py/codescout.py` (the active project) instead of the worktree. Noticed at once: the diff was saved, the main file restored with `git checkout -- src/cli/py/codescout.py` (the main checkout is back to its two untracked friction files only, as at the start) and the same diff applied in the worktree with `git apply`. Nothing else touched the main checkout.

## Declined
Nothing declined; no finding was wrong. The review's other minors were left alone.

Files: see `git show --stat ffb838011`.
