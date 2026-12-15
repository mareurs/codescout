# Task 7 report

Commit: 4e5ced410 `feat(box): nested collections in the usage, measure.py and the collections spec`

## Implemented
- Usage line in `src/cli/boxes/new.rs` (NEW_USAGE) is the exact brief text. (It already carried a different "(<box>/<group>/<collection>, at any depth)" wording from an earlier task; replaced.)
- End-to-end test `a_nested_collection_works_end_to_end` in `src/cli/boxes/mod.rs` tests, with a `drive` helper that dispatches as `run` does (make, write, mv, else evaluate_run), with no binary, no process exit, `Session::none()`. Steps: `new worklog harness/evals/cm` and `.../recon` (readmes exist, no group readme); `cm add --kind friction --title ...`; `harness/evals/recon add ...`; `harness/evals list` lists both entries and both addresses; `cm show <entry>` (bare leaf); `harness find giraffe|zebra`; then flat `harness/old` created, one entry added, committed, `mv harness/old harness/evals/old --apply` succeeds, and `harness find okapi` finds the entry under `harness/evals/old`.
- `measure.py` `grown_boxes`: globs `*/**/readme.md`, names a collection by the folders between `docs/boxes/` and its readme joined by `/`, skips box readmes (depth 1) and any readme with a `files`, `scripts` or hidden folder below the box (new `SUPPORT_FOLDERS`). Test `test_a_grown_from_line_names_a_nested_collection_by_its_folders` (includes an attached `files/e/readme.md` that must not count).
- Spec amendment: `docs/superpowers/specs/2026-11-24-box-collections-design.md` has no "Amendments" section and no heading "Within B, the layout" (it is a bold paragraph inside `## Approaches`; earlier amendments are not recorded in this file). Added an "Amendments." bullet after decision ii in `## Approaches` dated 2026-12-15 citing the bug path, stating decision i becomes "the collection of a file is its parent folder; a group folder holds no readme".
- Surfaces: `src/main.rs` clap help of `codescout box` (`<box>/<collection>` now says the collection may be `<group>/.../<name>` and a group is read as a box of its collections); `src/cli/boxes/mod.rs` module doc line 3 likewise.

## TDD evidence
- measure.py RED: `python3 -m pytest docs/boxes/scripts/tests/test_measure.py -q` -> `1 failed, 40 passed`: `assert ['work/log'] == ['harness/evals/cm', 'work/log']`.
- GREEN after the fix: `41 passed`.
- End-to-end test: Step 2 expectation was a pass; it first failed only for test-authoring reasons (worklog needs `--kind`; git commit needs `-c user.name/user.email`), then passed. No production bug of the nested model was exposed: open, read, write, scratch-free path, `Aim::Box` routing for a group key, `mv` into a group and `find` on the box all worked.

## Tests run
- `python3 -m pytest docs/boxes/scripts/tests/test_measure.py -q`: 41 passed.
- `scripts/with-slot.sh cargo test --lib -- cli::boxes`: 1429 passed, 0 failed (includes the new test).
- `scripts/with-slot.sh cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `./bundled/fmt-mine.sh --check`: first reported two rustfmt diffs in my test; fixed with `rustfmt --edition 2021 src/cli/boxes/mod.rs src/main.rs`; check now clean. The commit hook's rustfmt check passed.
- `./scripts/gate.sh` NOT run (controller's ruling).

## Surfaces grepped
Grepped `<box>/<collection>`, `BOX/COLL`, `<box>/<coll`, "two-level/two segments/one slash" in `src/` (md and rs), `src/prompts/` (guides, mod.rs), `.codescout/system-prompt.md`, `docs/boxes/**/readme.md` and verb scripts.
- Changed: `src/main.rs` help (agent-facing), `mod.rs` module doc.
- Left alone: `core.rs` usages (`<box>/<collection> end`, `--to <box>/<collection>`, `BOX/COLL`), `scratch.rs`/`promote.rs` messages, `new.rs` typed_help, `context-miner.md`, `pika/readme.md`, `frictions/scripts/check.py`: these use `<collection>` as a placeholder and do not state or imply two segments; `mv.rs` MV_USAGE and help already say "any folder depth"; `src/prompts/mod.rs:4135/4190` is a test that names the layout and the address as placeholders; `names.rs`/`promote.rs` internal doc comments (not agent-facing); bug, friction, residual and horizon entries are history.

## Plan-versus-code differences
- Brief step 6 (claude-plugins) skipped by ruling; nothing outside this worktree touched. `layout_changes.py:37` `COLLECTION_README` still needs the nested form.
- No "Within B, the layout" heading exists; amendment placed in `## Approaches` after decision ii.

## Self-review / concerns
- The test dispatch (`drive`) mirrors the make/write/mv/read branches of `run` but not `run`'s pre/post steps (skeleton, sweep, scratch promotion, usage row); scratch and `box open` of a group are not exercised.
- `add` without `--text` avoids real stdin in the test; `write` still takes the process stdin (null under nextest, terminal under cargo test: both read empty).
- The "not committed: ..." lines printed in the test output are the normal commit-line notes of an uncommitted checkout.
- measure.py skips a readme below a `files`/`scripts`/hidden folder at any depth after the box key; a box whose own first folder is such a name would be skipped.
