# Task 4 report: a file that build.rs names is read by a program

Status: DONE_WITH_CONCERNS. Commit cc4b25191 `fix(librarian): a file under a path a build script names is read by a program`. Only `src/librarian/code_refs.rs` changed.

## Implemented
- `pub(crate) fn build_rs_paths(blob, text, root) -> Vec<String>`: scans double-quoted literals outside `//` comments (a `//` inside a string is not a comment), strips a leading `cargo:rerun-if-changed=` or `cargo::rerun-if-changed=`, resolves against the folder of `blob` (`resolve_in`), and keeps a literal that names an existing file (`rel`) or folder (`rel/`). It drops absolute literals, ones that climb out of the checkout, and ones that resolve to the whole checkout (`""`, `.`).
- `note_include_str_paths` became `note_named_paths`: for a `.rs` file it adds the `include_str!` paths (as before) and, when the file is named `build.rs`, the `build_rs_paths`. A `build.rs` with no `include_str!` is no longer skipped. Both walks (Git index and no-index) call it, so both use the rule.
- `read_by_a_program` now also accepts a markdown path under a named folder, by testing each ancestor folder plus `/` against the set (O(depth)). The set is built once per call (no-index walk) or cached (index walk). `build.rs` is read once per build, not per file.
- Doc comments of `read_by_a_program` and `include_named_paths` updated.

## Tests (all in `code_refs::tests`)
- `a_folder_a_build_script_names_holds_files_read_by_a_program` (brief 1).
- `a_literal_in_a_comment_or_naming_nothing_counts_for_nothing` (brief 2; also `.`, `""`, `../outside`, a literal in a non-build.rs file).
- `a_rerun_if_changed_literal_names_a_path_from_the_folder_of_its_build_script` (prefix form, both prefixes, a single file, a nested `crates/e/build.rs` resolved from its folder).
- `a_committed_build_script_names_files_read_by_a_program` (the Git-index walk).
- `build_rs_paths_names_folders_with_a_slash_and_files_without` (the interface).

## TDD
RED: with a stub returning `[]`, `scripts/with-slot.sh cargo test --lib librarian::code_refs` gave 15 passed, 4 failed (the four positive tests, e.g. `assertion left == right failed: docs/x/files/k/a.md left: false right: true`). The "counts for nothing" test passes on the stub by construction; it guards against an over-eager implementation.
GREEN: 19 passed, 0 failed. `cargo test --lib librarian::` 3833 passed, 0 failed (includes the `event_create` and `event_create_derived` callers). `cargo clippy --lib --tests -- -D warnings` clean. `rustfmt --check` clean (run directly; the shared-checkout guard did not need bypassing).

## Real-repo probe (temporary test, removed before commit)
With this worktree's real `build.rs`: `src/prompts/source.md` true, `src/prompts/guides/librarian.md` true, `docs/PROBES.md` false. `build_rs_paths` returned: `src/markdown/prompt_markers.rs`, `src/markdown/prompt_assembly.rs`, `src/`, `crates/`, `bundled/`, `build.rs`, `Cargo.toml`, `Cargo.lock`, `docs/PROGRESSIVE_DISCOVERABILITY.md`, `docs/trackers/operator-rules.md`, `src/prompts/source.md`, `src/prompts/`, `src/prompts/workspace_onboarding_prompt.md`, `src/prompts/guides/`.

## Concerns
1. The box text folder is NOT named by any literal in the real `build.rs`. The task context assumed `println!("cargo:rerun-if-changed=docs/boxes/context-engineering/composition/files")` is in `build.rs`. It is not: `build.rs` uses `prompt_assembly::BOX_TEXT_DIR` (a literal in `src/markdown/prompt_assembly.rs`, `#[path]`-included) and `build.rs:222-228` prints the watched path with `{}` (the folder itself, or its parent while the folder is absent). So the new rule does not make `docs/boxes/context-engineering/composition/files/**.md` read by a program in this repo. Once Task 7 migrates segments they would be flagged as orphans by the audit. Fix options for the controller: (a) put a plain literal in `build.rs` that names the folder, which `build.rs:222-228` deliberately avoids while the folder is absent (`build_rs_paths` needs it to exist); (b) extend the rule to the files `build.rs` includes by `#[path]` (`prompt_assembly.rs`), which the brief's interface does not cover; (c) add a separate rule. I did not change `build.rs` (outside the task's file list).
2. Over-reach in this repo: `build.rs` names `src/`, `crates/` and `bundled/` (the `DIRTY_SCOPE` constants, passed to `rerun-if-changed`), so every markdown file under those folders now counts as read by a program. That is correct under the generic rule, but it hides orphans under `src/` and `crates/`. The index-walk cache is keyed on HEAD and the index entries, so a folder created after the cache was built is seen only after a source file changes (the same staleness `include_str!` paths already have for working-tree edits).

## Fix report (commit 99723ef24, rulings A and B)

Changes:
- `src/librarian/code_refs.rs` `build_rs_paths`: a FOLDER counts only when its literal had a `cargo:rerun-if-changed=` or `cargo::rerun-if-changed=` prefix (watched); a FILE counts plain or prefixed. Doc comment updated; signature unchanged.
- `build.rs`: the box text folder is named by literals (`cargo:rerun-if-changed=docs/boxes/context-engineering/composition/files` when the folder exists, else the parent `.../composition`), plus `assert_eq!("docs/boxes/context-engineering/composition/files", prompt_assembly::BOX_TEXT_DIR, "...")` so the literal cannot drift. The "missing path reruns every build" comment is kept.

Covering tests (new): `only_a_watched_folder_of_a_build_script_is_a_build_input` (`&["src"]` plain folder names nothing, `src/a.md` false; watched `docs/x/files` true; plain file literal `docs/plain.md` true) and `the_real_build_script_names_the_box_text_folder` (copies the real build.rs, via CARGO_MANIFEST_DIR at run time, into a temp root with `docs/boxes/context-engineering/composition/files/k/a.md` and `src/prompts/README.md`: first true, second false). The other tests were unchanged (their folder fixtures already used the rerun-if-changed form).
Mutation check: removing `&& watched` made both new tests fail (`...is_a_build_input` panicked at line 1072, `...names_the_box_text_folder` at 1100); restored.

Commands and results:
- `cargo test --lib librarian::code_refs`: 21 passed, 0 failed.
- `cargo build`: ran the script clean; a second `cargo build` finished in 0.19s with no Compiling line (script not rerun).
- `cargo clippy --lib --tests -- -D warnings`: clean. `rustfmt --check` on both files: clean.
- `cargo test --lib prompts`: 202 passed, 1 ignored. `cargo test --test build_rs_reads_its_own_tree`: 1 passed.

Residual note: while `docs/boxes/context-engineering/composition/files` does not exist (today), the fallback literal watches the parent `.../composition` with the prefix, so every markdown file under `composition/` (entries and readme) counts as read by a program until the `files` folder exists. It ends once Task 7 creates the folder; the ruling asked for the parent literal.

## Fix round 1 (rulings A amended and D, Important 2)

Changes:
- `build_rs_paths` (`src/librarian/code_refs.rs`): only a literal with the `cargo:rerun-if-changed=` or `cargo::rerun-if-changed=` prefix counts, file or folder. A plain literal names nothing. Doc comments of `read_by_a_program`, `include_named_paths`, `note_named_paths` and the tests' comments updated.
- `build.rs`: the `.../composition/files` `println!` literal and its `assert_eq!` against `BOX_TEXT_DIR` stay. The missing-folder fallback prints the parent through `Path::new(prompt_assembly::BOX_TEXT_DIR).parent()` (not a literal), with the rerun-every-build comment kept and the reason for the non-literal added.

Tests (all in `code_refs::tests`):
- `a_literal_in_a_comment_or_naming_nothing_counts_for_nothing`: fixtures the rule would accept but for one refusal: a commented prefixed `docs/y` (exists), an absolute prefixed `/docs/other.md` (exists), a missing path, `.`, the empty path, plain folder and plain file literals (both exist), a prefixed literal in a file not named build.rs. All false.
- `a_literal_may_climb_within_the_checkout_but_not_out_of_it` (new): from `crates/e/build.rs`, `../../docs/other.md` is read, and `build_rs_paths` returns exactly `["docs/other.md"]`; `../../../x.md` would land on an existing file outside the checkout (`outer/x.md`) and is dropped.
- `only_a_watched_path_of_a_build_script_is_a_build_input` (renamed, flipped): the plain file literal `docs/plain.md` is now false, plain `"src"` false, watched folder true.
- `the_real_build_script_names_the_box_text_folder` (extended, reads the real build.rs): with `files/` present, `composition/files/k/a.md` true, `composition/readme.md` false, `src/prompts/README.md` false; with `files/` absent, `composition/readme.md` false and `src/prompts/README.md` false (the guard for the amended Ruling A).

Mutation results (each applied to the real code, tests run, then restored from a saved copy):
1. `//` arm replaced by `'/' if false =>`: FAILED `a_literal_in_a_comment_or_naming_nothing_counts_for_nothing` (21 passed, 1 failed).
2. absolute refusal `.filter(|lit| !lit.starts_with('/'))` replaced by `.filter(|_| true)`: FAILED the same test.
3. climb-out refusal (`resolve_in(...)` given a naive `or_else` fallback join): FAILED `a_literal_may_climb_within_the_checkout_but_not_out_of_it`.
The restored file was confirmed (no mutation text left, 22 pass).

Commands and results: `cargo test --lib librarian::code_refs` 22 passed; `--lib librarian::tools::event_create` 40 passed; `--lib prompts` 202 passed, 1 ignored; `--test build_rs_reads_its_own_tree` 1 passed; `cargo build` ran the script clean, the second `cargo build` finished in 0.15s with no Compiling line; `cargo clippy --lib --tests -- -D warnings` clean; rustfmt --check clean on both files.
